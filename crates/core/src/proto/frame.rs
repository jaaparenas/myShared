//! Control-stream framing (`docs/PROTOCOL.md` §2):
//! `len: u32 LE` followed by a CBOR payload.

use serde::{de::DeserializeOwned, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::error::ProtoError;
use crate::limits::MAX_CONTROL_FRAME;

fn eof_or_io(e: std::io::Error) -> ProtoError {
    if e.kind() == std::io::ErrorKind::UnexpectedEof {
        ProtoError::UnexpectedEof
    } else {
        ProtoError::Io(e)
    }
}

pub async fn write_frame<W: AsyncWrite + Unpin, T: Serialize>(
    w: &mut W,
    msg: &T,
) -> Result<(), ProtoError> {
    let mut payload = Vec::new();
    ciborium::ser::into_writer(msg, &mut payload).map_err(|e| ProtoError::Encode(e.to_string()))?;
    let len = payload.len();
    if len == 0 {
        return Err(ProtoError::EmptyFrame);
    }
    if len > MAX_CONTROL_FRAME {
        return Err(ProtoError::FrameTooLarge(len));
    }
    let len = u32::try_from(len).map_err(|_| ProtoError::FrameTooLarge(len))?;
    w.write_all(&len.to_le_bytes()).await?;
    w.write_all(&payload).await?;
    w.flush().await?;
    Ok(())
}

/// Reads one frame. `Ok(None)` means a clean EOF at a frame boundary.
pub async fn read_frame<R: AsyncRead + Unpin, T: DeserializeOwned>(
    r: &mut R,
) -> Result<Option<T>, ProtoError> {
    let mut first = [0u8; 1];
    if r.read(&mut first).await? == 0 {
        return Ok(None);
    }
    let mut rest = [0u8; 3];
    r.read_exact(&mut rest).await.map_err(eof_or_io)?;
    let len = usize::try_from(u32::from_le_bytes([first[0], rest[0], rest[1], rest[2]]))
        .map_err(|_| ProtoError::FrameTooLarge(usize::MAX))?;
    if len == 0 {
        return Err(ProtoError::EmptyFrame);
    }
    if len > MAX_CONTROL_FRAME {
        return Err(ProtoError::FrameTooLarge(len));
    }
    let mut buf = vec![0u8; len];
    r.read_exact(&mut buf).await.map_err(eof_or_io)?;
    let msg =
        ciborium::de::from_reader(buf.as_slice()).map_err(|e| ProtoError::Decode(e.to_string()))?;
    Ok(Some(msg))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::messages::*;

    fn member(id: MemberId, nick: &str, host: bool) -> MemberInfo {
        MemberInfo {
            id,
            nickname: nick.to_string(),
            is_host: host,
            joined_at: 1_700_000_000_000,
        }
    }

    fn file_meta() -> FileMeta {
        FileMeta {
            name: "a.txt".to_string(),
            size: 5,
            chunk_size: crate::limits::CHUNK_SIZE,
            total_chunks: 1,
            root: [9u8; 32],
        }
    }

    fn chat() -> ChatMessage {
        ChatMessage {
            id: 7,
            from: 1,
            from_nickname: "Ana".to_string(),
            ts: 1_700_000_000_123,
            client_msg_id: Some("cid-1".to_string()),
            body: MessageBody::File {
                file_id: 3,
                meta: file_meta(),
            },
        }
    }

    fn all_client_msgs() -> Vec<ClientMsg> {
        vec![
            ClientMsg::Join {
                version: crate::limits::PROTOCOL_VERSION,
                secret: [1u8; 32],
                nickname: "Ana".to_string(),
            },
            ClientMsg::SendText {
                client_msg_id: "cid-1".to_string(),
                text: "hi".to_string(),
            },
            ClientMsg::OfferFile {
                client_msg_id: "cid-2".to_string(),
                meta: file_meta(),
            },
            ClientMsg::SetNickname {
                nickname: "Bea".to_string(),
            },
            ClientMsg::ChunkRequest {
                req_id: 1,
                file_id: 2,
                index: 3,
            },
            ClientMsg::ChunkCancel { req_id: 4 },
            ClientMsg::ServeError {
                relay_id: 5,
                code: ErrorCode::FileGone,
            },
            ClientMsg::Ping { nonce: 6 },
            ClientMsg::Pong { nonce: 7 },
            ClientMsg::Leave,
        ]
    }

    fn all_server_msgs() -> Vec<ServerMsg> {
        vec![
            ServerMsg::Welcome {
                you: 1,
                members: vec![member(1, "Ana", true), member(2, "Bea", false)],
                history: vec![chat()],
                gone_files: vec![3],
            },
            ServerMsg::Reject {
                code: ErrorCode::BadSecret,
            },
            ServerMsg::Message { msg: chat() },
            ServerMsg::MemberJoined {
                member: member(2, "Bea", false),
            },
            ServerMsg::MemberLeft { member_id: 2 },
            ServerMsg::MemberUpdated {
                member: member(1, "Ana2", true),
                old_nickname: "Ana".to_string(),
            },
            ServerMsg::FileGone { file_id: 3 },
            ServerMsg::Error {
                code: ErrorCode::TextTooLong,
                client_msg_id: Some("cid".to_string()),
            },
            ServerMsg::ServeChunk {
                relay_id: 1,
                file_id: 2,
                index: 3,
            },
            ServerMsg::CancelServe { relay_id: 4 },
            ServerMsg::ChunkError {
                req_id: 5,
                code: ErrorCode::Timeout,
            },
            ServerMsg::Ping { nonce: 8 },
            ServerMsg::Pong { nonce: 9 },
            ServerMsg::RoomClosed,
        ]
    }

    #[tokio::test]
    async fn roundtrip_client_and_server_msgs() {
        let (mut a, mut b) = tokio::io::duplex(64 * 1024);
        for m in all_client_msgs() {
            write_frame(&mut a, &m).await.expect("write");
            let back: ClientMsg = read_frame(&mut b).await.expect("read").expect("frame");
            assert_eq!(back, m);
        }
        for m in all_server_msgs() {
            write_frame(&mut a, &m).await.expect("write");
            let back: ServerMsg = read_frame(&mut b).await.expect("read").expect("frame");
            assert_eq!(back, m);
        }
    }

    #[tokio::test]
    async fn rejects_zero_and_oversize_len() {
        let (mut a, mut b) = tokio::io::duplex(64);
        a.write_all(&0u32.to_le_bytes()).await.expect("write");
        assert!(matches!(
            read_frame::<_, ClientMsg>(&mut b).await,
            Err(ProtoError::EmptyFrame)
        ));
        let big = u32::try_from(MAX_CONTROL_FRAME + 1).expect("fits");
        a.write_all(&big.to_le_bytes()).await.expect("write");
        assert!(matches!(
            read_frame::<_, ClientMsg>(&mut b).await,
            Err(ProtoError::FrameTooLarge(_))
        ));
    }

    #[tokio::test]
    async fn clean_eof_is_none() {
        let (a, mut b) = tokio::io::duplex(64);
        drop(a);
        assert!(read_frame::<_, ClientMsg>(&mut b)
            .await
            .expect("read")
            .is_none());
    }

    #[tokio::test]
    async fn eof_mid_frame_is_error() {
        let (mut a, mut b) = tokio::io::duplex(64);
        // Announce 10 bytes, send 2, then drop the writer.
        a.write_all(&10u32.to_le_bytes()).await.expect("write");
        a.write_all(&[1u8, 2u8]).await.expect("write");
        drop(a);
        let err = read_frame::<_, ClientMsg>(&mut b).await.expect_err("eof");
        assert!(matches!(err, ProtoError::UnexpectedEof | ProtoError::Io(_)));
    }
}
