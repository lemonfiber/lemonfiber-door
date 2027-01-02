use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::{Joining, Unjoined, BETWEEN};

#[tokio::test(start_paused = true)]
async fn refusals_are_said_at_once_and_then_counted_until_a_minute_has_passed() {
    let said = Arc::new(Mutex::new(Vec::new()));
    let heard = Arc::clone(&said);
    let joining = Joining::telling(move |line| {
        if let Ok(mut said) = heard.lock() {
            said.push(line.to_owned());
        }
    });
    let lines = || said.lock().map(|said| said.clone()).unwrap_or_default();

    joining.refused(Unjoined::Nobody);
    assert_eq!(lines().len(), 1);
    joining.refused(Unjoined::Nobody);
    joining.refused(Unjoined::Unknown);
    assert_eq!(lines().len(), 1);

    tokio::time::sleep(BETWEEN + Duration::from_secs(1)).await;
    joining.refused(Unjoined::Unknown);
    let lines = lines();
    assert_eq!(lines.len(), 2);
    assert!(lines
        .last()
        .is_some_and(|line| line.contains("2 with no token") && line.contains("2 because")));
}
