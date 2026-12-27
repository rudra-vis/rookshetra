use crate::error::SourceError;
use crate::ports::GameSource;
use time::OffsetDateTime;

/// `known_user` must have at least two games with different `played_at` values.
pub async fn source_contract<S: GameSource>(source: &S, known_user: &str) {
    let all = source
        .fetch_since(known_user, None)
        .await
        .expect("fetch all");
    assert!(
        all.len() >= 2,
        "contract needs a user with two or more games"
    );
    assert!(
        all.windows(2).all(|w| w[0].played_at <= w[1].played_at),
        "oldest first"
    );

    let after_first = source
        .fetch_since(known_user, Some(all[0].played_at))
        .await
        .expect("fetch since");
    assert!(
        after_first.len() < all.len(),
        "`since` excludes games at or before it"
    );
    assert!(after_first.iter().all(|g| g.played_at > all[0].played_at));

    let future = OffsetDateTime::UNIX_EPOCH + time::Duration::days(100_000);
    assert!(
        source
            .fetch_since(known_user, Some(future))
            .await
            .expect("fetch future")
            .is_empty()
    );

    let missing = source.fetch_since("nobody-by-this-name", None).await;
    assert_eq!(
        missing.err(),
        Some(SourceError::UserNotFound("nobody-by-this-name".into()))
    );
}
