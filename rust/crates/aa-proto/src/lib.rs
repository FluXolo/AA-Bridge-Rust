//! Android Auto protocol framing, protobuf codec, TLSv1.2 channel, service discovery,
//! night mode solar calculation, diagnostic probes, and AA receiver session state machine.

pub mod framing;
pub mod identity;
pub mod night_mode;
pub mod probes;
pub mod protobuf;
pub mod service_discovery;
pub mod session;
pub mod tls_channel;

pub use framing::AaFraming;
pub use identity::{AaIdentity, IdentityError};
pub use night_mode::is_night;
pub use protobuf::{ProtoError, ProtobufField, ProtobufWriter};
pub use service_discovery::{
    AaResolution, AaServiceDiscovery, ResolveConfigInput, ServiceDiscoveryConfig,
};
pub use session::{AaSession, AaSessionCallbacks, AaSessionConfig, TouchPointer};
pub use tls_channel::{AaMessage, AaTlsChannel, TlsChannelError};
