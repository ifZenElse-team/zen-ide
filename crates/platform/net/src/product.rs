use std::sync::{PoisonError, RwLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Product {
    pub name: &'static str,
    pub version: &'static str,
}

impl Product {
    pub const UNNAMED: Self = Self { name: "Zen IDE", version: "0.0.0" };

    #[must_use]
    pub fn user_agent(&self, client: &str) -> String {
        format!("{client}/{} ({})", self.version, self.name)
    }
}

static CURRENT: RwLock<Product> = RwLock::new(Product::UNNAMED);

pub fn set_product(name: &'static str, version: &'static str) {
    let product = Product {
        name: if name.is_empty() { Product::UNNAMED.name } else { name },
        version: if version.is_empty() { Product::UNNAMED.version } else { version },
    };
    *CURRENT.write().unwrap_or_else(PoisonError::into_inner) = product;
}

#[must_use]
pub fn product() -> Product {
    *CURRENT.read().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_user_agent_names_the_client_the_version_and_the_product() {
        let product = Product { name: "GoGarden", version: "26.11.11" };
        assert_eq!(product.user_agent("ZenIDE-HttpClient"), "ZenIDE-HttpClient/26.11.11 (GoGarden)");
    }

    #[test]
    fn a_product_never_set_is_zen_ide_0_0_0() {
        assert_eq!(Product::UNNAMED, Product { name: "Zen IDE", version: "0.0.0" });
    }

    #[test]
    fn the_product_set_last_is_the_one_read_and_empty_parts_stay_unnamed() {
        set_product("GoGarden", "26.11.11");
        assert_eq!(product(), Product { name: "GoGarden", version: "26.11.11" });
        set_product("", "");
        assert_eq!(product(), Product::UNNAMED);
    }
}
