//! What a program takes. It is a program of its own, since other tests beside it take something too.
#![cfg(any(windows, target_os = "linux", target_os = "macos"))]

use std::hint::black_box;
use std::time::Duration;
use umodo_core::os::load::{give_back, memory, worked};

#[test]
fn what_was_freed_goes_back() {
    let me = std::process::id();
    let before = memory(me).unwrap();
    // Many small pieces, as lists of things have them.
    let mut l: Vec<Option<Box<[u8; 400]>>> = (0..400_000u32).map(|n| Some(Box::new([n as u8 | 1; 400]))).collect();
    let most = memory(black_box(me)).unwrap();
    assert!(most > before + 120_000_000, "{before} {most}");
    // Some of them are still needed.
    l.iter_mut().enumerate().filter(|(n, _)| n % 20_000 >= 100).for_each(|(_, x)| *x = None);
    give_back();
    let now = memory(me).unwrap();
    println!("{before} {most} {now}");
    assert!(now < before + (most - before) / 2, "{before} {most} {now}");
    assert!(l.iter().enumerate().all(|(n, x)| x.as_ref().is_none_or(|x| **x == [n as u8 | 1; 400])));
}

#[test]
fn how_long_it_has_worked() {
    let t = worked();
    let mut n = 0u64;
    while worked() < t + Duration::from_millis(40) {
        n = black_box(n + 1);
    }
    assert!(memory(u32::MAX - 1).is_none());
}
