//! Light fuzzing: malformed input must never panic (`docs/TESTING.md` §3).

use myshared_core::proto::frame::read_frame;
use myshared_core::proto::messages::ClientMsg;
use myshared_core::Ticket;

fn next(seed: &mut u64) -> u64 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    *seed
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn frames_never_panic() {
    let mut seed = 0x0123_4567_89ab_cdefu64;
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

    for i in 0..20_000 {
        let len = usize::try_from(next(&mut seed) % 300).expect("len");
        let mut bytes = vec![0u8; len];
        for b in bytes.iter_mut() {
            *b = u8::try_from(next(&mut seed) % 256).expect("byte");
        }

        // Frames: any bytes, including valid length prefixes with garbage.
        let (mut writer, mut reader) = tokio::io::duplex(1024);
        let _ = tokio::io::AsyncWriteExt::write_all(&mut writer, &bytes).await;
        drop(writer);
        let _ = read_frame::<_, ClientMsg>(&mut reader).await;

        // Tickets: random bodies (some with the right prefix).
        let body_len = usize::try_from(next(&mut seed) % 64).expect("body len");
        let mut body = String::new();
        for _ in 0..body_len {
            let idx = usize::try_from(next(&mut seed) % alphabet.len() as u64).expect("idx");
            body.push(char::from(alphabet[idx]));
        }
        let s = if i % 3 == 0 {
            format!("myshared:v2:{body}")
        } else if i % 3 == 1 {
            format!("myshared:v1:{body}")
        } else {
            body
        };
        let _ = Ticket::decode(&s);
    }
}
