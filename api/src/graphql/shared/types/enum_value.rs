use app::domain;
use async_graphql::{Object, OutputType};
use std::fmt::Display;

macro_rules! impl_enum_value {
    ($name:ident, $domain_type:ty, $enum_type:ty, $graphql_name:literal) => {
        #[derive(Debug, Clone)]
        pub struct $name {
            value: $domain_type,
        }

        impl From<$domain_type> for $name {
            fn from(value: $domain_type) -> Self {
                Self { value }
            }
        }

        #[Object(name = $graphql_name)]
        impl $name
        where
            $domain_type: Clone + Display + Send + Sync,
            $enum_type: From<$domain_type> + OutputType,
        {
            async fn value(&self) -> $enum_type {
                self.value.clone().into()
            }

            async fn label(&self) -> String {
                self.value.to_string()
            }
        }
    };
}

#[derive(async_graphql::Enum, Copy, Clone, Eq, PartialEq)]
#[graphql(remote = "domain::user::Gender")]
pub enum Gender {
    Male,
    Female,
}

impl_enum_value!(GenderValue, domain::user::Gender, Gender, "GenderValue");
