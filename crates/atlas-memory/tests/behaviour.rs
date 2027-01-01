//! Behaviour lock for the embedding-provider seam (`embedding.rs`): what its
//! callers rely on. Changing it is a deliberate edit here in the same change.

// ─── EmbeddingProvider seam ──────────────────────────────────────────────────

/// `MiniLmProvider` implements this trait; changing its method set or
/// signatures breaks the provider.
#[test]
fn embedding_provider_trait_shape_is_unchanged() {
    use atlas_memory::embedding::{EmbeddingError, EmbeddingProvider};

    struct Fake;

    #[async_trait::async_trait]
    impl EmbeddingProvider for Fake {
        fn name(&self) -> &str {
            "fake"
        }
        fn dimensions(&self) -> usize {
            3
        }
        async fn embed_batch(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, EmbeddingError> {
            Ok(texts.iter().map(|_| vec![0.1, 0.2, 0.3]).collect())
        }
    }

    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    rt.block_on(async {
        let f = Fake;
        assert_eq!(f.name(), "fake");
        assert_eq!(f.dimensions(), 3);

        // The default `embed` must delegate to `embed_batch`.
        let one = f.embed("hello").await.unwrap();
        assert_eq!(one, vec![0.1, 0.2, 0.3]);

        let many = f
            .embed_batch(&["a".to_string(), "b".to_string()])
            .await
            .unwrap();
        assert_eq!(many.len(), 2);
    });
}
