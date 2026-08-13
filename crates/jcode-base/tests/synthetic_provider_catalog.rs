use jcode_base::provider_catalog::{
    SYNTHETIC_EMBEDDING_MODEL, openai_compatible_profile_model_supports_chat,
    openai_compatible_profile_model_supports_image_input,
};

#[test]
fn synthetic_model_capability_metadata_distinguishes_chat_vision_and_embeddings() {
    assert!(openai_compatible_profile_model_supports_chat(
        "synthetic",
        "syn:large:text"
    ));
    assert!(!openai_compatible_profile_model_supports_chat(
        "synthetic",
        SYNTHETIC_EMBEDDING_MODEL
    ));
    assert_eq!(
        openai_compatible_profile_model_supports_image_input("synthetic", "syn:large:vision"),
        Some(true)
    );
    assert_eq!(
        openai_compatible_profile_model_supports_image_input("synthetic", "syn:large:text"),
        Some(false)
    );
}
