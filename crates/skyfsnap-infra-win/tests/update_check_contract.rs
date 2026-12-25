//! Asks the real GitHub for the newest release. Needs a network, so run it by hand:
//! `cargo test -p skyfsnap-infra-win --test update_check_contract -- --ignored`

#![cfg(windows)]

use skyfsnap_infra_win::update_check::{check_for_update, known_update};

#[test]
#[ignore = "needs a network"]
fn finds_the_newest_release() {
    let newer = check_for_update().expect("answer from GitHub");
    println!("newer than this build: {newer:?}");
    assert_eq!(newer, known_update());
}
