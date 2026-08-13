use jcode_provider_core::Provider;
use jcode_provider_openrouter_runtime::OpenRouterProvider;
use std::ffi::OsString;

struct EnvVarGuard {
    key: &'static str,
    previous: Option<OsString>,
}

impl EnvVarGuard {
    fn set(key: &'static str, value: impl AsRef<std::ffi::OsStr>) -> Self {
        let previous = std::env::var_os(key);
        jcode_base::env::set_var(key, value);
        Self { key, previous }
    }
}

impl Drop for EnvVarGuard {
    fn drop(&mut self) {
        if let Some(previous) = &self.previous {
            jcode_base::env::set_var(self.key, previous);
        } else {
            jcode_base::env::remove_var(self.key);
        }
    }
}

#[test]
fn synthetic_runtime_identity_and_image_capabilities_are_specific() {
    let _lock = jcode_base::storage::lock_test_env();
    let _synthetic_key = EnvVarGuard::set("SYNTHETIC_API_KEY", "synthetic-test-key");
    let provider = OpenRouterProvider::new_openai_compatible_profile_runtime(
        jcode_base::provider_catalog::SYNTHETIC_PROFILE,
    )
    .expect("build synthetic runtime");

    assert_eq!(provider.runtime_display_name(), "Synthetic");
    assert_eq!(Provider::display_name(&provider), "Synthetic");
    assert_eq!(
        provider.direct_openai_compatible_route_parts(),
        Some((
            "Synthetic".to_string(),
            "openai-compatible:synthetic".to_string(),
            "https://api.synthetic.new/openai/v1".to_string(),
        ))
    );

    provider.set_model("syn:large:text").expect("text model");
    assert!(!provider.supports_image_input());

    provider
        .set_model("syn:small:vision")
        .expect("vision model");
    assert!(provider.supports_image_input());

    let routes = provider.model_routes();
    let vision = routes
        .iter()
        .find(|route| route.model == "syn:small:vision")
        .expect("vision route");
    assert!(vision.detail.contains("role: fast vision, image input"));
    assert!(
        vision
            .detail
            .contains("billing: Synthetic subscription or usage-based API credits")
    );
}
