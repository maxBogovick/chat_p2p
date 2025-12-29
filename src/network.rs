use anyhow::Result;
use futures::StreamExt;
use libp2p::{
    core::Transport,
    gossipsub, identify, kad, mdns, noise, ping,
    swarm::{NetworkBehaviour, SwarmEvent},
    yamux, PeerId, Swarm, Multiaddr,
};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::time::Duration;
use tokio::sync::mpsc;
use tracing::{info, debug, warn, error};

use crate::message::{ChatMessage, NetworkMessage};

#[derive(NetworkBehaviour)]
#[behaviour(out_event = "MyBehaviourEvent")]
pub struct ChatBehaviour {
    pub gossipsub: gossipsub::Behaviour,
    pub mdns: mdns::tokio::Behaviour,
    pub identify: identify::Behaviour,
    pub kademlia: kad::Behaviour<kad::store::MemoryStore>,
    pub ping: ping::Behaviour,
}

#[derive(Debug)]
pub enum MyBehaviourEvent {
    Gossipsub(gossipsub::Event),
    Mdns(mdns::Event),
    Identify(identify::Event),
    Kademlia(kad::Event),
    Ping(ping::Event),
}

impl From<gossipsub::Event> for MyBehaviourEvent {
    fn from(event: gossipsub::Event) -> Self {
        MyBehaviourEvent::Gossipsub(event)
    }
}

impl From<mdns::Event> for MyBehaviourEvent {
    fn from(event: mdns::Event) -> Self {
        MyBehaviourEvent::Mdns(event)
    }
}

impl From<identify::Event> for MyBehaviourEvent {
    fn from(event: identify::Event) -> Self {
        MyBehaviourEvent::Identify(event)
    }
}

impl From<kad::Event> for MyBehaviourEvent {
    fn from(event: kad::Event) -> Self {
        MyBehaviourEvent::Kademlia(event)
    }
}

impl From<ping::Event> for MyBehaviourEvent {
    fn from(event: ping::Event) -> Self {
        MyBehaviourEvent::Ping(event)
    }
}

pub enum PeerEvent {
    PeerConnected(String),
    PeerDisconnected(String),
}

pub struct P2PNetwork {
    swarm: Swarm<ChatBehaviour>,
    message_sender: mpsc::UnboundedSender<ChatMessage>,
    peer_event_sender: mpsc::UnboundedSender<PeerEvent>,
    peer_id: PeerId,
    username: String,
    listen_port: Option<u16>,
}

impl P2PNetwork {
    pub async fn new(
        username: String,
        message_sender: mpsc::UnboundedSender<ChatMessage>,
        peer_event_sender: mpsc::UnboundedSender<PeerEvent>,
    ) -> Result<Self> {
        info!("Creating new P2P network for user: {}", username);

        let local_key = libp2p::identity::Keypair::generate_ed25519();
        let peer_id = local_key.public().to_peer_id();

        info!("Generated peer ID: {}", peer_id);

        let message_id_fn = |message: &gossipsub::Message| {
            let mut s = DefaultHasher::new();
            message.data.hash(&mut s);
            gossipsub::MessageId::from(s.finish().to_string())
        };

        let gossipsub_config = gossipsub::ConfigBuilder::default()
            .heartbeat_interval(Duration::from_secs(1))
            .validation_mode(gossipsub::ValidationMode::Strict)
            .message_id_fn(message_id_fn)
            .build()
            .expect("Valid config");

        let gossipsub = gossipsub::Behaviour::new(
            gossipsub::MessageAuthenticity::Signed(local_key.clone()),
            gossipsub_config,
        )
        .expect("Correct configuration");

        let mdns = mdns::tokio::Behaviour::new(mdns::Config::default(), peer_id)
            .expect("Failed to create mDNS behaviour");

        let identify = identify::Behaviour::new(identify::Config::new(
            "/p2p-chat/1.0.0".to_string(),
            local_key.public(),
        ));

        // Kademlia DHT для глобального peer discovery
        let mut kademlia = kad::Behaviour::new(peer_id, kad::store::MemoryStore::new(peer_id));
        // Настраиваем Kademlia в server mode для участия в DHT
        kademlia.set_mode(Some(kad::Mode::Server));

        // Ping для проверки соединений
        let ping = ping::Behaviour::new(ping::Config::new());

        let behaviour = ChatBehaviour {
            gossipsub,
            mdns,
            identify,
            kademlia,
            ping,
        };

        // TCP транспорт с noise и yamux
        let transport = libp2p::tcp::tokio::Transport::default()
            .upgrade(libp2p::core::upgrade::Version::V1)
            .authenticate(noise::Config::new(&local_key).expect("Failed to create noise config"))
            .multiplex(yamux::Config::default())
            .boxed();

        let mut swarm =
            Swarm::new(transport, behaviour, peer_id, libp2p::swarm::Config::with_tokio_executor());

        let topic = gossipsub::IdentTopic::new("chat");
        info!("Subscribing to gossipsub topic: chat");
        swarm.behaviour_mut().gossipsub.subscribe(&topic)?;

        info!("Starting to listen on 0.0.0.0:0");
        swarm.listen_on("/ip4/0.0.0.0/tcp/0".parse()?)?;

        // Добавляем публичные bootstrap ноды для подключения к глобальной сети
        info!("Adding bootstrap nodes for peer discovery");
        let bootstrap_nodes = vec![
            // Публичные IPFS bootstrap ноды
            "/dnsaddr/bootstrap.libp2p.io/p2p/QmNnooDu7bfjPFoTZYxMNLWUQJyrVwtbZg5gBMjTezGAJN",
            "/dnsaddr/bootstrap.libp2p.io/p2p/QmQCU2EcMqAqQPR2i9bChDtGNJchTbq5TbXJJ16u19uLTa",
            "/dnsaddr/bootstrap.libp2p.io/p2p/QmbLHAnMoJPWSCR5Zhtx6BHJX9KiKNN6tpvbUcqanj75Nb",
            "/dnsaddr/bootstrap.libp2p.io/p2p/QmcZf59bWwK5XFi76CZX8cbJ4BhTzzA3gU1ZjYZcYW3dwt",
        ];

        for node in bootstrap_nodes {
            match node.parse::<Multiaddr>() {
                Ok(addr) => {
                    info!("Adding bootstrap node: {}", addr);
                    // Добавляем в kad для peer discovery
                    if let Some(peer_id) = addr.iter().find_map(|p| {
                        if let libp2p::multiaddr::Protocol::P2p(peer_id) = p {
                            Some(peer_id)
                        } else {
                            None
                        }
                    }) {
                        swarm.behaviour_mut().kademlia.add_address(&peer_id, addr.clone());
                        // Пытаемся подключиться
                        if let Err(e) = swarm.dial(addr) {
                            warn!("Failed to dial bootstrap node: {:?}", e);
                        }
                    }
                }
                Err(e) => {
                    warn!("Invalid bootstrap address {}: {:?}", node, e);
                }
            }
        }

        // Запускаем bootstrap процесс в Kademlia
        info!("Starting Kademlia bootstrap");
        if let Err(e) = swarm.behaviour_mut().kademlia.bootstrap() {
            warn!("Kademlia bootstrap failed: {:?}", e);
        }

        info!("P2P Network initialized successfully");

        Ok(Self {
            swarm,
            message_sender,
            peer_event_sender,
            peer_id,
            username,
            listen_port: None,
        })
    }

    pub fn get_listen_addresses(&self) -> Vec<String> {
        self.swarm
            .listeners()
            .map(|addr| addr.to_string())
            .collect()
    }

    pub fn peer_id(&self) -> PeerId {
        self.peer_id
    }

    pub fn peer_id_string(&self) -> String {
        bs58::encode(self.peer_id.to_bytes()).into_string()
    }

    pub fn send_message(&mut self, content: String) -> Result<()> {
        info!("Sending message: {}", content);

        let message = ChatMessage::new(
            self.peer_id_string(),
            self.username.clone(),
            content,
        );

        let network_msg = NetworkMessage::Chat(message);
        let data = bincode::serialize(&network_msg)?;

        let topic = gossipsub::IdentTopic::new("chat");
        match self.swarm
            .behaviour_mut()
            .gossipsub
            .publish(topic, data) {
            Ok(_) => {
                info!("Message published to gossipsub");
                Ok(())
            }
            Err(e) => {
                error!("Failed to publish message: {:?}", e);
                Err(e.into())
            }
        }
    }

    pub fn dial_peer(&mut self, peer_id: &str) -> Result<()> {
        let decoded = bs58::decode(peer_id).into_vec()?;
        let peer_id = PeerId::from_bytes(&decoded)?;

        self.swarm.dial(peer_id)?;
        Ok(())
    }

    pub async fn run(&mut self) -> Result<()> {
        info!("Starting network event loop");
        loop {
            match self.swarm.select_next_some().await {
                SwarmEvent::Behaviour(MyBehaviourEvent::Gossipsub(
                    gossipsub::Event::Message {
                        propagation_source: _,
                        message_id: _,
                        message,
                    },
                )) => {
                    debug!("Received gossipsub message");
                    if let Ok(network_msg) = bincode::deserialize::<NetworkMessage>(&message.data)
                    {
                        if let NetworkMessage::Chat(chat_msg) = network_msg {
                            if chat_msg.sender_id != self.peer_id_string() {
                                info!("Received chat message from {}: {}", chat_msg.sender_name, chat_msg.content);
                                let _ = self.message_sender.send(chat_msg);
                            }
                        }
                    }
                }
                SwarmEvent::Behaviour(MyBehaviourEvent::Mdns(mdns::Event::Discovered(
                    list,
                ))) => {
                    for (peer_id, multiaddr) in list {
                        info!("mDNS Discovered peer: {} at {}", peer_id, multiaddr);

                        // Add peer to gossipsub
                        self.swarm.behaviour_mut().gossipsub.add_explicit_peer(&peer_id);
                        info!("Added peer {} to gossipsub", peer_id);

                        // Add peer address to kademlia
                        self.swarm
                            .behaviour_mut()
                            .kademlia
                            .add_address(&peer_id, multiaddr.clone());

                        info!("Sending peer connected event for {}", peer_id);
                        let _ = self
                            .peer_event_sender
                            .send(PeerEvent::PeerConnected(bs58::encode(peer_id.to_bytes()).into_string()));
                    }
                }
                SwarmEvent::Behaviour(MyBehaviourEvent::Mdns(mdns::Event::Expired(list))) => {
                    for (peer_id, _multiaddr) in list {
                        warn!("Peer expired: {}", peer_id);
                        self.swarm
                            .behaviour_mut()
                            .gossipsub
                            .remove_explicit_peer(&peer_id);
                        let _ = self
                            .peer_event_sender
                            .send(PeerEvent::PeerDisconnected(bs58::encode(peer_id.to_bytes()).into_string()));
                    }
                }
                SwarmEvent::ConnectionEstablished { peer_id, endpoint, .. } => {
                    info!("Connection established with: {} via {}", peer_id, endpoint.get_remote_address());
                }
                SwarmEvent::ConnectionClosed { peer_id, cause, .. } => {
                    warn!("Connection closed with: {} (cause: {:?})", peer_id, cause);
                }
                SwarmEvent::NewListenAddr { address, .. } => {
                    info!("Listening on: {}", address);

                    // Extract port if it's a TCP address
                    if let Some(port) = address.iter().find_map(|proto| {
                        if let libp2p::multiaddr::Protocol::Tcp(p) = proto {
                            Some(p)
                        } else {
                            None
                        }
                    }) {
                        self.listen_port = Some(port);
                    }
                }
                SwarmEvent::IncomingConnection { local_addr, send_back_addr, .. } => {
                    info!("Incoming connection from {} to {}", send_back_addr, local_addr);
                }
                SwarmEvent::Behaviour(MyBehaviourEvent::Gossipsub(gossipsub::Event::Subscribed { peer_id, topic })) => {
                    info!("Peer {} subscribed to topic: {}", peer_id, topic);
                }
                SwarmEvent::Behaviour(MyBehaviourEvent::Gossipsub(gossipsub::Event::Unsubscribed { peer_id, topic })) => {
                    warn!("Peer {} unsubscribed from topic: {}", peer_id, topic);
                }
                SwarmEvent::Behaviour(MyBehaviourEvent::Ping(event)) => {
                    debug!("Ping event: {:?}", event);
                }
                SwarmEvent::Behaviour(MyBehaviourEvent::Identify(event)) => {
                    debug!("Identify event: {:?}", event);
                }
                SwarmEvent::Behaviour(MyBehaviourEvent::Kademlia(event)) => {
                    match &event {
                        kad::Event::RoutingUpdated { peer, .. } => {
                            debug!("Kademlia routing updated for peer: {}", peer);
                        }
                        kad::Event::RoutablePeer { peer, .. } => {
                            debug!("Discovered routable peer via Kademlia: {}", peer);
                        }
                        kad::Event::PendingRoutablePeer { peer, .. } => {
                            debug!("Pending routable peer: {}", peer);
                        }
                        _ => {
                            debug!("Kademlia event: {:?}", event);
                        }
                    }
                }
                evt => {
                    debug!("Network event: {:?}", evt);
                }
            }
        }
    }
}
