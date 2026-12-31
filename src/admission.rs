use super::*;

#[test]
fn block_only_first_accept_without_heads() {
    for empty in [true, false] {
        let mut modes = vec![];
        accept_batch(empty,
            |nonblocking| { modes.push(nonblocking); modes.len() < 2 });
        assert_eq!(modes, [!empty, true]);
    }
}

#[test]
fn evict_largest_unfinished_head() {
    struct Idle;
    impl Read for Idle {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::WouldBlock.into())
        }
    }
    let mut idle = VecDeque::new();
    for size in
    [1].into_iter().chain(std::iter::repeat_n(16384, 510)).chain([32768]) {
        let mut p = Pending::new(Idle, Instant::now());
        p.bytes = vec![b'a';size];
        idle.push_back(p);
    }
    poll_heads(&mut idle, Duration::from_secs(10), |_| unreachable!());
    assert_eq!(idle[0].bytes.len(), 1);
    assert_eq!(idle.len(), 511);
    assert!(idle.iter().all(|p| p.bytes.len()<=16384));
}
