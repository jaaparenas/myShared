//! DTOs shared with the frontend (`docs/TAURI_BRIDGE.md` §3).

use myshared_core::{ChatMessage, CloseReason, ErrorCode, MemberInfo, MessageBody, RoomEvent};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    pub default_nickname: String,
    pub download_dir: String,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct RoomInfo {
    /// Increments every time a room is created or joined. Events carry it too.
    pub room: u32,
    pub ticket: String,
    pub me: u32,
    pub is_host: bool,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct MemberDto {
    pub id: u32,
    pub nickname: String,
    pub is_host: bool,
    pub joined_at: u64,
}

#[derive(Serialize, Clone)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum BodyDto {
    Text {
        text: String,
    },
    File {
        file_id: u64,
        name: String,
        size: u64,
    },
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct MessageDto {
    pub id: u64,
    pub from: u32,
    pub from_nickname: String,
    pub ts: u64,
    pub client_msg_id: Option<String>,
    pub body: BodyDto,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub enum CloseReasonDto {
    YouLeft,
    HostClosed,
    ConnectionLost,
    Disconnected,
}

#[derive(Serialize, Clone)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum EventDto {
    Welcome {
        you: u32,
        members: Vec<MemberDto>,
        history: Vec<MessageDto>,
        gone_files: Vec<u64>,
    },
    Message {
        message: MessageDto,
    },
    MemberJoined {
        member: MemberDto,
    },
    MemberLeft {
        member_id: u32,
    },
    MemberUpdated {
        member: MemberDto,
        old_nickname: String,
    },
    FileGone {
        file_id: u64,
    },
    ActionFailed {
        code: ErrorCode,
        client_msg_id: Option<String>,
    },
    ShareProgress {
        client_msg_id: String,
        hashed_bytes: u64,
        total_bytes: u64,
    },
    ShareFailed {
        client_msg_id: String,
        code: ErrorCode,
    },
    DownloadStarted {
        download_id: u64,
        file_id: u64,
        path: String,
    },
    DownloadProgress {
        download_id: u64,
        file_id: u64,
        done_bytes: u64,
        total_bytes: u64,
        bytes_per_sec: u64,
    },
    DownloadFinished {
        download_id: u64,
        file_id: u64,
        path: String,
    },
    DownloadFailed {
        download_id: u64,
        file_id: u64,
        code: ErrorCode,
    },
    DownloadCancelled {
        download_id: u64,
        file_id: u64,
    },
    Closed {
        reason: CloseReasonDto,
    },
}

#[derive(Serialize, Clone)]
pub struct EventEnvelope {
    pub room: u32,
    pub event: EventDto,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShareItem {
    pub client_msg_id: String,
    pub path: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShareResult {
    pub client_msg_id: String,
    pub error: Option<ErrorCode>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalFileInfo {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub is_dir: bool,
}

fn path_string(path: &std::path::Path) -> String {
    path.to_string_lossy().into_owned()
}

impl From<MemberInfo> for MemberDto {
    fn from(m: MemberInfo) -> Self {
        MemberDto {
            id: m.id,
            nickname: m.nickname,
            is_host: m.is_host,
            joined_at: m.joined_at,
        }
    }
}

impl From<ChatMessage> for MessageDto {
    fn from(m: ChatMessage) -> Self {
        MessageDto {
            id: m.id,
            from: m.from,
            from_nickname: m.from_nickname,
            ts: m.ts,
            client_msg_id: m.client_msg_id,
            body: match m.body {
                MessageBody::Text { text } => BodyDto::Text { text },
                MessageBody::File { file_id, meta } => BodyDto::File {
                    file_id,
                    name: meta.name,
                    size: meta.size,
                },
            },
        }
    }
}

impl From<CloseReason> for CloseReasonDto {
    fn from(r: CloseReason) -> Self {
        match r {
            CloseReason::YouLeft => CloseReasonDto::YouLeft,
            CloseReason::HostClosed => CloseReasonDto::HostClosed,
            CloseReason::ConnectionLost => CloseReasonDto::ConnectionLost,
            CloseReason::Disconnected => CloseReasonDto::Disconnected,
        }
    }
}

impl From<RoomEvent> for EventDto {
    fn from(e: RoomEvent) -> Self {
        match e {
            RoomEvent::Welcome {
                you,
                members,
                history,
                gone_files,
            } => EventDto::Welcome {
                you,
                members: members.into_iter().map(MemberDto::from).collect(),
                history: history.into_iter().map(MessageDto::from).collect(),
                gone_files,
            },
            RoomEvent::Message(message) => EventDto::Message {
                message: message.into(),
            },
            RoomEvent::MemberJoined(member) => EventDto::MemberJoined {
                member: member.into(),
            },
            RoomEvent::MemberLeft { member_id } => EventDto::MemberLeft { member_id },
            RoomEvent::MemberUpdated {
                member,
                old_nickname,
            } => EventDto::MemberUpdated {
                member: member.into(),
                old_nickname,
            },
            RoomEvent::FileGone { file_id } => EventDto::FileGone { file_id },
            RoomEvent::ActionFailed {
                code,
                client_msg_id,
            } => EventDto::ActionFailed {
                code,
                client_msg_id,
            },
            RoomEvent::ShareProgress {
                client_msg_id,
                hashed_bytes,
                total_bytes,
            } => EventDto::ShareProgress {
                client_msg_id,
                hashed_bytes,
                total_bytes,
            },
            RoomEvent::ShareFailed {
                client_msg_id,
                code,
            } => EventDto::ShareFailed {
                client_msg_id,
                code,
            },
            RoomEvent::DownloadStarted {
                download_id,
                file_id,
                path,
            } => EventDto::DownloadStarted {
                download_id,
                file_id,
                path: path_string(&path),
            },
            RoomEvent::DownloadProgress {
                download_id,
                file_id,
                done_bytes,
                total_bytes,
                bytes_per_sec,
            } => EventDto::DownloadProgress {
                download_id,
                file_id,
                done_bytes,
                total_bytes,
                bytes_per_sec,
            },
            RoomEvent::DownloadFinished {
                download_id,
                file_id,
                path,
            } => EventDto::DownloadFinished {
                download_id,
                file_id,
                path: path_string(&path),
            },
            RoomEvent::DownloadFailed {
                download_id,
                file_id,
                code,
            } => EventDto::DownloadFailed {
                download_id,
                file_id,
                code,
            },
            RoomEvent::DownloadCancelled {
                download_id,
                file_id,
            } => EventDto::DownloadCancelled {
                download_id,
                file_id,
            },
            RoomEvent::Closed { reason } => EventDto::Closed {
                reason: reason.into(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn member() -> MemberDto {
        MemberDto {
            id: 1,
            nickname: "Ana".to_string(),
            is_host: true,
            joined_at: 1_700_000_000_000,
        }
    }

    fn message() -> MessageDto {
        MessageDto {
            id: 7,
            from: 1,
            from_nickname: "Ana".to_string(),
            ts: 1_700_000_000_123,
            client_msg_id: Some("cid-1".to_string()),
            body: BodyDto::Text {
                text: "hi".to_string(),
            },
        }
    }

    #[test]
    fn event_json_shape() {
        let m = member();
        let cases: Vec<(EventDto, &str)> = vec![
            (
                EventDto::Welcome {
                    you: 1,
                    members: vec![m.clone()],
                    history: vec![message()],
                    gone_files: vec![3],
                },
                "welcome",
            ),
            (EventDto::Message { message: message() }, "message"),
            (EventDto::MemberJoined { member: m.clone() }, "memberJoined"),
            (EventDto::MemberLeft { member_id: 2 }, "memberLeft"),
            (
                EventDto::MemberUpdated {
                    member: m.clone(),
                    old_nickname: "Ana".to_string(),
                },
                "memberUpdated",
            ),
            (EventDto::FileGone { file_id: 3 }, "fileGone"),
            (
                EventDto::ActionFailed {
                    code: ErrorCode::RateLimited,
                    client_msg_id: Some("c".to_string()),
                },
                "actionFailed",
            ),
            (
                EventDto::ShareProgress {
                    client_msg_id: "c".to_string(),
                    hashed_bytes: 1,
                    total_bytes: 2,
                },
                "shareProgress",
            ),
            (
                EventDto::ShareFailed {
                    client_msg_id: "c".to_string(),
                    code: ErrorCode::FileEmpty,
                },
                "shareFailed",
            ),
            (
                EventDto::DownloadStarted {
                    download_id: 1,
                    file_id: 2,
                    path: "/tmp/a".to_string(),
                },
                "downloadStarted",
            ),
            (
                EventDto::DownloadProgress {
                    download_id: 1,
                    file_id: 2,
                    done_bytes: 3,
                    total_bytes: 4,
                    bytes_per_sec: 5,
                },
                "downloadProgress",
            ),
            (
                EventDto::DownloadFinished {
                    download_id: 1,
                    file_id: 2,
                    path: "/tmp/a".to_string(),
                },
                "downloadFinished",
            ),
            (
                EventDto::DownloadFailed {
                    download_id: 1,
                    file_id: 2,
                    code: ErrorCode::Corrupted,
                },
                "downloadFailed",
            ),
            (
                EventDto::DownloadCancelled {
                    download_id: 1,
                    file_id: 2,
                },
                "downloadCancelled",
            ),
            (
                EventDto::Closed {
                    reason: CloseReasonDto::YouLeft,
                },
                "closed",
            ),
        ];
        for (event, tag) in cases {
            let value = serde_json::to_value(&event).expect("event json");
            assert_eq!(value["type"], json!(tag), "event {tag}");
        }
    }

    #[test]
    fn camel_case_fields() {
        let value = serde_json::to_value(EventDto::MemberLeft { member_id: 7 }).expect("json");
        assert_eq!(value["memberId"], json!(7));

        let value = serde_json::to_value(EventDto::MemberUpdated {
            member: member(),
            old_nickname: "A".to_string(),
        })
        .expect("json");
        assert_eq!(value["oldNickname"], json!("A"));
        assert_eq!(value["member"]["joinedAt"], json!(1_700_000_000_000u64));
        assert_eq!(value["member"]["isHost"], json!(true));

        let value = serde_json::to_value(EventDto::DownloadProgress {
            download_id: 1,
            file_id: 2,
            done_bytes: 3,
            total_bytes: 4,
            bytes_per_sec: 5,
        })
        .expect("json");
        assert_eq!(value["downloadId"], json!(1));
        assert_eq!(value["doneBytes"], json!(3));
        assert_eq!(value["bytesPerSec"], json!(5));

        let value = serde_json::to_value(MessageDto {
            body: BodyDto::File {
                file_id: 9,
                name: "foto.jpg".to_string(),
                size: 10,
            },
            ..message()
        })
        .expect("json");
        assert_eq!(value["fromNickname"], json!("Ana"));
        assert_eq!(value["clientMsgId"], json!("cid-1"));
        assert_eq!(value["body"]["kind"], json!("file"));
        assert_eq!(value["body"]["fileId"], json!(9));
        assert_eq!(value["body"]["name"], json!("foto.jpg"));
    }

    #[test]
    fn error_code_serializes_as_name() {
        assert_eq!(
            serde_json::to_value(ErrorCode::BadTicket).expect("json"),
            json!("BadTicket")
        );
        assert_eq!(
            serde_json::to_value(ErrorCode::UnsupportedVersion).expect("json"),
            json!("UnsupportedVersion")
        );
    }

    #[test]
    fn close_reason_camel() {
        assert_eq!(
            serde_json::to_value(CloseReasonDto::HostClosed).expect("json"),
            json!("hostClosed")
        );
        assert_eq!(
            serde_json::to_value(CloseReasonDto::ConnectionLost).expect("json"),
            json!("connectionLost")
        );
        assert_eq!(
            serde_json::to_value(CloseReasonDto::YouLeft).expect("json"),
            json!("youLeft")
        );
        assert_eq!(
            serde_json::to_value(CloseReasonDto::Disconnected).expect("json"),
            json!("disconnected")
        );
    }

    #[test]
    fn event_envelope_shape() {
        let env = EventEnvelope {
            room: 3,
            event: EventDto::FileGone { file_id: 4 },
        };
        let value = serde_json::to_value(&env).expect("json");
        assert_eq!(value["room"], json!(3));
        assert_eq!(value["event"]["type"], json!("fileGone"));
        assert_eq!(value["event"]["fileId"], json!(4));
    }
}
