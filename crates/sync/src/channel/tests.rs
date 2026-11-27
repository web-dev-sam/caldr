use std::collections::VecDeque;

use tokio::io::duplex;

use super::*;
use crate::transport::stream;

/// Both ends of a finished handshake with no static keys, run in memory.
fn handshaken() -> (HandshakeState, HandshakeState) {
    let pattern = || "Noise_NN_25519_ChaChaPoly_BLAKE2s".parse().unwrap();
    let mut calling = snow::Builder::new(pattern()).build_initiator().unwrap();
    let mut answering = snow::Builder::new(pattern()).build_responder().unwrap();
    let (mut message, mut payload) = (vec![0; MAX_FRAME], vec![0; MAX_FRAME]);
    let length = calling.write_message(&[], &mut message).unwrap();
    answering
        .read_message(&message[..length], &mut payload)
        .unwrap();
    let length = answering.write_message(&[], &mut message).unwrap();
    calling
        .read_message(&message[..length], &mut payload)
        .unwrap();
    (calling, answering)
}

/// Frames kept in memory: written to the back, read from the front.
#[derive(Default)]
struct Queue(VecDeque<Vec<u8>>);

impl FrameRead for Queue {
    fn read_frame(&mut self) -> impl Future<Output = std::io::Result<Option<Vec<u8>>>> + Send {
        std::future::ready(Ok(self.0.pop_front()))
    }
}

impl FrameWrite for Queue {
    fn write_frame(&mut self, frame: &[u8]) -> impl Future<Output = std::io::Result<()>> + Send {
        self.0.push_back(frame.to_vec());
        std::future::ready(Ok(()))
    }
}

#[tokio::test]
async fn messages_of_any_size_arrive_whole_and_in_order_both_ways() {
    let (one, other) = duplex(64 * 1024);
    let (one_read, one_write) = tokio::io::split(one);
    let (other_read, other_write) = tokio::io::split(other);
    let (one_read, one_write) = stream(one_read, one_write);
    let (other_read, other_write) = stream(other_read, other_write);
    let (calling, answering) = handshaken();
    let (mut one_open, mut one_seal) = split_channel(calling, one_read, one_write);
    let (mut other_open, mut other_seal) = split_channel(answering, other_read, other_write);

    let large: Vec<u8> = (0..300_000_u32).map(|n| (n % 251) as u8).collect();
    let exact = vec![7; PART];
    let sending = async {
        one_seal.send(&large).await.unwrap();
        one_seal.send(&[]).await.unwrap();
        one_seal.send(&exact).await.unwrap();
        one_seal.send(b"last").await.unwrap();
    };
    let back = async {
        other_seal.send(&large).await.unwrap();
    };
    let receiving = async {
        assert_eq!(other_open.receive().await.unwrap().unwrap(), large);
        assert_eq!(other_open.receive().await.unwrap().unwrap(), b"");
        assert_eq!(other_open.receive().await.unwrap().unwrap(), exact);
        assert_eq!(other_open.receive().await.unwrap().unwrap(), b"last");
    };
    let receiving_back = async {
        assert_eq!(one_open.receive().await.unwrap().unwrap(), large);
    };
    tokio::join!(sending, back, receiving, receiving_back);
}

#[tokio::test]
async fn a_changed_frame_is_refused() {
    let (calling, answering) = handshaken();
    let (_, mut sealer) = split_channel(calling, Queue::default(), Queue::default());
    sealer.send(b"hello").await.unwrap();
    let mut frame = sealer.write.0.pop_front().unwrap();
    frame[3] ^= 1;
    let (mut opener, _) =
        split_channel(answering, Queue(VecDeque::from([frame])), Queue::default());
    assert!(matches!(opener.receive().await, Err(SyncError::Noise(_))));
}

#[tokio::test]
async fn a_message_cut_short_is_an_error_not_an_end() {
    let (calling, answering) = handshaken();
    let (_, mut sealer) = split_channel(calling, Queue::default(), Queue::default());
    sealer.send(&vec![1; PART * 2]).await.unwrap();
    sealer.write.0.pop_back();
    let (mut opener, _) = split_channel(answering, Queue(sealer.write.0.clone()), Queue::default());
    assert!(matches!(opener.receive().await, Err(SyncError::Closed)));
}

fn split_channel<R: FrameRead, W: FrameWrite>(
    state: HandshakeState,
    read: R,
    write: W,
) -> (Opener<R>, Sealer<W>) {
    split(state, read, write).unwrap()
}
