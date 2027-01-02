use std::time::Duration;

use super::stopped;

#[tokio::test]
async fn the_door_stops_where_the_engine_or_an_interrupt_asks_it_to() {
    for asked in ["-TERM", "-INT"] {
        let stopped = stopped().unwrap_or_else(|why| unreachable!("{why}"));
        let sent = tokio::task::spawn_blocking(move || {
            std::process::Command::new("kill")
                .args([asked, &std::process::id().to_string()])
                .status()
        })
        .await;
        assert!(
            sent.is_ok_and(|sent| sent.is_ok_and(|sent| sent.success())),
            "{asked}"
        );
        assert!(
            tokio::time::timeout(Duration::from_secs(5), stopped)
                .await
                .is_ok(),
            "{asked}"
        );
    }
}
