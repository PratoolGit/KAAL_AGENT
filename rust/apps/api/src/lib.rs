//! KAAL application server library. The desktop shell starts it in-process;
//! `kaal-api` can also run standalone for development.

pub mod google_oauth;
pub mod oauth;
pub mod routes;
pub mod startup;
pub mod state;

pub use routes::{router, router_with_dist};
pub use state::{AppState, VERSION, default_data_dir};
