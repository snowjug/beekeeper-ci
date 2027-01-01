//! The protocol of the pipe between a hook that waits and the notch. The platform makes the pipe (one connection for
//! each request, this user only, never over the network) and checks that both ends run Beekeeper's own program. Over
//! it: the notch sends a random challenge; the hook sends it back with its own nonce and what the agent asks; the answer
//! must carry the hook's nonce and the digest of exactly what was sent. No answer is ever written to a file.

use std::io::{self, Read, Write};

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use super::note::{self, Note};
use super::request::{ALLOW, DENY, OPTIONS};

/// The most bytes of a frame.
pub const FRAME: usize = 64 << 10;

#[derive(Debug, Serialize, Deserialize)]
pub struct Challenge {
    pub challenge: String,
}

/// What a hook asks the notch.
#[derive(Debug, Serialize, Deserialize)]
pub struct Ask {
    pub challenge: String,
    pub nonce: String,
    /// The name of its note, which shows that the question is still open.
    pub stem: String,
    pub note: Note,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Answer {
    pub nonce: String,
    pub digest: String,
    pub choice: String,
}

/// Writes a message with its length; returns the bytes of the message.
pub fn send<W: Write>(to: &mut W, message: &impl Serialize) -> io::Result<Vec<u8>> {
    let bytes = serde_json::to_vec(message)?;
    let length = u32::try_from(bytes.len())
        .ok()
        .filter(|_| bytes.len() <= FRAME)
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData))?;
    let mut framed = length.to_le_bytes().to_vec();
    framed.extend_from_slice(&bytes);
    to.write_all(&framed)?;
    to.flush()?;
    Ok(bytes)
}

/// Reads one message's bytes.
pub fn receive<R: Read>(from: &mut R) -> io::Result<Vec<u8>> {
    let mut length = [0; 4];
    from.read_exact(&mut length)?;
    let length = u32::from_le_bytes(length) as usize;
    if length > FRAME {
        return Err(io::Error::from(io::ErrorKind::InvalidData));
    }
    let mut bytes = vec![0; length];
    from.read_exact(&mut bytes)?;
    Ok(bytes)
}

pub fn digest(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The hook's question, answering the notch's challenge.
pub fn question(challenge: &[u8], nonce: &str, stem: &str, note: &Note) -> Option<Ask> {
    let challenge: Challenge = serde_json::from_slice(challenge).ok()?;
    Some(Ask {
        challenge: challenge.challenge,
        nonce: nonce.to_string(),
        stem: stem.to_string(),
        note: note.clone(),
    })
}

/// A hook's question as the notch takes it: answering this challenge, sound, and for an agent that can be answered.
pub fn accept(frame: &[u8], challenge: &str) -> Option<Ask> {
    let ask: Ask = serde_json::from_slice(frame).ok()?;
    if ask.challenge != challenge || !note::is_stem(&ask.stem) || ask.nonce.len() != 32 {
        return None;
    }
    let note = ask.note.sound()?;
    let answerable = super::Tool::named(&note.agent).is_some_and(super::Tool::can_answer);
    (answerable && note.ask.is_some()).then_some(Ask { note, ..ask })
}

/// The choice of an answer, when it is for this nonce and exactly what was sent.
pub fn verdict(frame: &[u8], nonce: &str, sent: &str) -> Option<String> {
    let answer: Answer = serde_json::from_slice(frame).ok()?;
    let choice = &answer.choice;
    let known =
        choice == ALLOW || choice == DENY || choice.parse::<usize>().is_ok_and(|n| n < OPTIONS);
    (answer.nonce == nonce && answer.digest == sent && known).then_some(answer.choice)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notch::agents::request::{Kind, Request};

    const NONCE: &str = "00112233445566778899aabbccddeeff";

    fn frame(message: &impl Serialize) -> Vec<u8> {
        let mut pipe = Vec::new();
        send(&mut pipe, message).unwrap();
        receive(&mut pipe.as_slice()).unwrap()
    }

    #[test]
    fn an_answer_is_only_for_what_was_asked_on_this_connection() {
        let note = Note {
            agent: "claude".into(),
            ask: Some(Request::new(Kind::Command, "Bash\ncommand: ls")),
            ..Default::default()
        };
        let challenge = frame(&Challenge {
            challenge: "c1".into(),
        });
        let ask = question(&challenge, NONCE, "claude-00", &note).unwrap();
        let sent = frame(&ask);
        assert!(accept(&sent, "c2").is_none());
        let taken = accept(&sent, "c1").unwrap();
        assert_eq!(taken.note.ask, note.ask);
        let reply = |nonce: &str, digest: String, choice: &str| {
            frame(&Answer {
                nonce: nonce.into(),
                digest,
                choice: choice.into(),
            })
        };
        let digest_sent = digest(&sent);
        let answer = reply(&taken.nonce, digest_sent.clone(), ALLOW);
        assert_eq!(
            verdict(&answer, NONCE, &digest_sent).as_deref(),
            Some(ALLOW)
        );
        // Another connection's nonce, another request, or a choice there is not.
        assert!(verdict(&reply("x", digest_sent.clone(), ALLOW), NONCE, &digest_sent).is_none());
        assert!(verdict(&reply(NONCE, digest(b"other"), ALLOW), NONCE, &digest_sent).is_none());
        assert!(verdict(&reply(NONCE, digest_sent.clone(), "9"), NONCE, &digest_sent).is_none());
    }

    #[test]
    fn only_answerable_agents_and_short_frames() {
        let note = Note {
            agent: "gemini".into(),
            ask: Some(Request::new(Kind::Command, "ls")),
            ..Default::default()
        };
        let ask = question(
            &frame(&Challenge {
                challenge: "c".into(),
            }),
            NONCE,
            "gemini-00",
            &note,
        );
        assert!(accept(&frame(&ask.unwrap()), "c").is_none());
        let long = (FRAME as u32 + 1).to_le_bytes();
        assert!(receive(&mut long.as_slice()).is_err());
        assert!(send(&mut Vec::new(), &"x".repeat(FRAME)).is_err());
    }
}
