use super::*;

const LOW: PublicKey = PublicKey([1; 32]);
const HIGH: PublicKey = PublicKey([2; 32]);

fn task() -> AbortHandle {
    tokio::spawn(std::future::pending::<()>()).abort_handle()
}

/// Admits and records a session; answers its id, or `None` when refused.
fn connect(links: &mut Links, peer: PublicKey, dialed_by_us: bool, now: Instant) -> Option<u64> {
    match links.admit(peer, dialed_by_us, now) {
        Admission::Run(id) => {
            links.started(peer, id, dialed_by_us, task(), now);
            Some(id)
        }
        Admission::Refused => None,
    }
}

/// Which side dialed the session each device kept with the other: from the low key's view.
fn kept_dialed_by_low(low: &Links, high: &Links) -> (bool, bool) {
    (
        low.running[&HIGH].dialed_by_us,
        !high.running[&LOW].dialed_by_us,
    )
}

#[tokio::test]
async fn two_dials_at_once_leave_both_devices_on_the_one_the_lower_key_dialed() {
    let now = Instant::now();
    // Each order of arrival on each side.
    for low_first in [true, false] {
        for high_first in [true, false] {
            let (mut low, mut high) = (Links::new(LOW), Links::new(HIGH));
            if low_first {
                connect(&mut low, HIGH, true, now);
                connect(&mut low, HIGH, false, now);
            } else {
                connect(&mut low, HIGH, false, now);
                connect(&mut low, HIGH, true, now);
            }
            if high_first {
                connect(&mut high, LOW, true, now);
                connect(&mut high, LOW, false, now);
            } else {
                connect(&mut high, LOW, false, now);
                connect(&mut high, LOW, true, now);
            }
            assert_eq!(kept_dialed_by_low(&low, &high), (true, true));
        }
    }
}

#[tokio::test]
async fn a_new_session_dialed_the_same_way_replaces_the_running_one() {
    let now = Instant::now();
    let mut high = Links::new(HIGH);
    let first = connect(&mut high, LOW, false, now).unwrap();
    let second = connect(&mut high, LOW, false, now).unwrap();
    assert_ne!(first, second);
    assert!(
        !high.ended(LOW, first, now),
        "the replaced one ends unnoticed"
    );
    assert!(high.is_running(LOW));
    assert!(high.ended(LOW, second, now));
    assert!(!high.is_running(LOW));
}

#[tokio::test]
async fn a_settled_session_gives_way_to_a_dial_from_the_other_side() {
    let now = Instant::now();
    let mut low = Links::new(LOW);
    connect(&mut low, HIGH, true, now);
    assert_eq!(
        connect(&mut low, HIGH, false, now + Duration::from_secs(2)),
        None
    );
    assert!(connect(&mut low, HIGH, false, now + SETTLED).is_some());
    assert!(!low.running[&HIGH].dialed_by_us);
}

#[tokio::test]
async fn failed_dials_wait_longer_each_time_and_a_good_session_resets_the_wait() {
    let start = Instant::now();
    let mut links = Links::new(LOW);
    assert!(links.begin_dial(HIGH, start));
    assert!(!links.begin_dial(HIGH, start), "one dial at a time");
    links.dialed(HIGH, false, start);
    assert!(!links.begin_dial(HIGH, start));
    let mut at = start + RETRY_FIRST;
    let mut wait = RETRY_FIRST;
    for _ in 0..10 {
        assert!(!links.begin_dial(HIGH, at - Duration::from_millis(1)));
        assert!(links.begin_dial(HIGH, at));
        links.dialed(HIGH, false, at);
        wait = (wait * 2).min(RETRY_MAX);
        at += wait;
    }
    assert_eq!(wait, RETRY_MAX);
    links.dial_soon(HIGH, at - wait);
    assert!(links.begin_dial(HIGH, at - wait), "discovery dials at once");
    links.dialed(HIGH, true, at);
    let id = connect(&mut links, HIGH, true, at).unwrap();
    assert!(!links.begin_dial(HIGH, at), "no dial while a session runs");
    let later = at + RAN_WELL;
    assert!(links.ended(HIGH, id, later));
    assert!(links.begin_dial(HIGH, later + RETRY_FIRST));
}

#[tokio::test]
async fn once_closed_no_session_runs() {
    let now = Instant::now();
    let mut links = Links::new(LOW);
    connect(&mut links, HIGH, true, now);
    links.close();
    assert!(!links.is_running(HIGH));
    assert_eq!(links.admit(HIGH, true, now), Admission::Refused);
}
