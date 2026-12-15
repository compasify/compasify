//! One typed panel implementation, optionally exposed as a Component or a
//! trusted native crate. Database operations have no DSN, SQL or project id.
//! The caller always supplies a scoped host for the current invocation.
#![cfg_attr(target_arch = "wasm32", no_std)]

extern crate alloc;
use alloc::{string::String, vec::Vec};

#[cfg(not(target_arch = "wasm32"))]
pub mod native;

#[cfg(all(feature = "testing", not(target_arch = "wasm32")))]
pub mod testing;

#[cfg(target_arch = "wasm32")]
mod heap;

#[cfg(target_arch = "wasm32")]
#[doc(hidden)]
pub mod panel_wit {
    wit_bindgen::generate!({
        path: "wit",
        world: "test-cases",
        generate_all,
        pub_export_macro: true,
    });
}

#[cfg(target_arch = "wasm32")]
#[doc(hidden)]
pub mod http_wit {
    wit_bindgen::generate!({
        path: "wit",
        world: "http-probe",
        generate_all,
        pub_export_macro: true,
    });
}

#[cfg(target_arch = "wasm32")]
#[doc(hidden)]
pub mod component;

#[cfg(target_arch = "wasm32")]
pub use component::{Case, Command, Input, Output};
#[cfg(not(target_arch = "wasm32"))]
pub use native::{Case, Command, Input, Output};

/// The two adapters expose the same value types and operations; only the
/// representation at the boundary changes. No authority-bearing objects.
#[cfg(not(target_arch = "wasm32"))]
pub use integration_sdk::app_database::{
    Aggregate, Bulk, Cell, Change, Comparison, Condition, DatabaseError as DbError, Field, Join, JoinKind, Mutation,
    Ordering, Page, Predicate, Projection, Query, Source, Value, WriteKind, WriteResult,
};
#[cfg(target_arch = "wasm32")]
pub use panel_wit::compasify::app::database::{
    Aggregate, Batch as Bulk, Cell, Change, Comparison, Condition, DbError, Field, Join, JoinKind, Mutation, Ordering,
    Page, Predicate, Projection, QueryRequest as Query, Source, Value, WriteKind, WriteResult,
};

pub trait Db {
    fn query(&mut self, tx: Option<u64>, request: Query) -> Result<Page, DbError>;
    fn mutate(&mut self, tx: Option<u64>, request: Mutation) -> Result<WriteResult, DbError>;
    fn bulk(&mut self, tx: Option<u64>, request: Bulk) -> Result<Vec<WriteResult>, DbError>;
    fn begin(&mut self, key: &str) -> Result<u64, DbError>;
    fn commit(&mut self, id: u64) -> Result<(), DbError>;
    fn rollback(&mut self, id: u64) -> Result<(), DbError>;
}

/// A host-owned destination index, never a URL. Network access is not
/// declared by the panel world and remains disabled on both adapters.
pub trait Http {
    fn status(&mut self, _destination: u16) -> Result<u16, DbError> {
        Err(DbError::Forbidden)
    }
}

/// Reserved capabilities fail closed until a versioned host grants them.
pub trait Kv {
    fn get(&mut self, _key: &str) -> Result<Option<String>, DbError> {
        Err(DbError::Forbidden)
    }
    fn put(&mut self, _key: &str, _value: &str) -> Result<(), DbError> {
        Err(DbError::Forbidden)
    }
}

pub trait Secrets {
    /// A token value can never be returned through the app API.
    fn configured(&mut self, _name: &str) -> Result<bool, DbError> {
        Err(DbError::Forbidden)
    }
}

pub trait Ctx: Db + Http + Kv + Secrets {}
impl<T: Db + Http + Kv + Secrets> Ctx for T {}

pub trait App {
    fn run(ctx: &mut dyn Ctx, input: Input) -> Result<Output, DbError>;
}

#[cfg(not(target_arch = "wasm32"))]
#[macro_export]
macro_rules! export_app {
    ($app:ident) => {
        pub fn register() -> $crate::native::Invoke {
            $crate::native::invoke::<$app>
        }
    };
}

#[cfg(target_arch = "wasm32")]
#[macro_export]
macro_rules! export_app {
    ($app:ident) => {
        impl $crate::component::panel::Guest for $app {
            fn run(input: $crate::component::panel::Input) -> Result<$crate::Output, $crate::DbError> {
                $crate::component::invoke::<$app>(input)
            }
        }
        $crate::panel_wit::export!($app with_types_in $crate::panel_wit);
    };
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use native::{Answer, Call, Host};

    struct Unexpected;
    impl Host for Unexpected {
        fn dispatch(&mut self, _: Call) -> Result<Answer, DbError> {
            panic!("unexpected host call")
        }
    }
    struct Permissions;
    impl App for Permissions {
        fn run(ctx: &mut dyn Ctx, _: Input) -> Result<Output, DbError> {
            assert_eq!(ctx.status(0), Err(DbError::Forbidden));
            assert_eq!(ctx.get("state"), Err(DbError::Forbidden));
            assert_eq!(ctx.put("state", "value"), Err(DbError::Forbidden));
            assert_eq!(ctx.configured("token"), Err(DbError::Forbidden));
            Err(DbError::Forbidden)
        }
    }
    export_app!(Permissions);
    #[test]
    fn panel_has_no_implicit_grants() {
        let input = Input {
            issue_id: 1,
            actor_id: 1,
            operation_key: "check".into(),
            command: Command::List { cursor: None },
        };
        assert_eq!(register()(input, &mut Unexpected), Err(DbError::Forbidden));
    }
    #[test]
    fn database_interface_matches_the_host_contract() {
        assert_eq!(include_str!("../wit/database.wit"), integration_sdk::app_database::WIT);
    }
}
