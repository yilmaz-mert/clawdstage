//! Wire format: opcode and length as little-endian `u32`, then that many bytes of JSON.

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::{AppError, AppResult};

/// Far above anything Discord sends; checked before the buffer is allocated.
const MAX_PAYLOAD: usize = 256 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opcode {
    Handshake,
    Frame,
    Close,
    Ping,
    Pong,
}

impl Opcode {
    const fn code(self) -> u32 {
        match self {
            Self::Handshake => 0,
            Self::Frame => 1,
            Self::Close => 2,
            Self::Ping => 3,
            Self::Pong => 4,
        }
    }

    const fn from_code(code: u32) -> Option<Self> {
        match code {
            0 => Some(Self::Handshake),
            1 => Some(Self::Frame),
            2 => Some(Self::Close),
            3 => Some(Self::Ping),
            4 => Some(Self::Pong),
            _ => None,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Frame {
    pub opcode: Opcode,
    pub payload: Vec<u8>,
}

/// Header and payload go out in one write: Discord may read them as one message.
pub async fn write_frame<W: AsyncWrite + Unpin>(
    writer: &mut W,
    opcode: Opcode,
    payload: &[u8],
) -> AppResult<()> {
    let length =
        u32::try_from(payload.len()).map_err(|_| AppError::DiscordProtocol("payload too long"))?;
    let mut bytes = Vec::with_capacity(8 + payload.len());
    bytes.extend_from_slice(&opcode.code().to_le_bytes());
    bytes.extend_from_slice(&length.to_le_bytes());
    bytes.extend_from_slice(payload);
    writer.write_all(&bytes).await?;
    writer.flush().await?;
    Ok(())
}

/// Not cancel-safe: a dropped read loses its place in the stream.
pub async fn read_frame<R: AsyncRead + Unpin>(reader: &mut R) -> AppResult<Frame> {
    let opcode = Opcode::from_code(reader.read_u32_le().await?)
        .ok_or(AppError::DiscordProtocol("unknown opcode"))?;
    let length = usize::try_from(reader.read_u32_le().await?).unwrap_or(usize::MAX);
    if length > MAX_PAYLOAD {
        return Err(AppError::DiscordProtocol("frame too long"));
    }
    let mut payload = vec![0; length];
    reader.read_exact(&mut payload).await?;
    Ok(Frame { opcode, payload })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_frame_survives_the_round_trip() -> AppResult<()> {
        let mut bytes = Vec::new();
        write_frame(&mut bytes, Opcode::Frame, b"{}").await?;
        assert_eq!(bytes, [1, 0, 0, 0, 2, 0, 0, 0, b'{', b'}']);
        let frame = read_frame(&mut bytes.as_slice()).await?;
        assert_eq!(
            frame,
            Frame {
                opcode: Opcode::Frame,
                payload: b"{}".to_vec()
            }
        );
        Ok(())
    }

    #[tokio::test]
    async fn bad_headers_are_refused() {
        let huge = [1, 0, 0, 0, 0xff, 0xff, 0xff, 0xff];
        assert!(matches!(
            read_frame(&mut huge.as_slice()).await,
            Err(AppError::DiscordProtocol("frame too long"))
        ));
        let unknown = [9, 0, 0, 0, 0, 0, 0, 0];
        assert!(matches!(
            read_frame(&mut unknown.as_slice()).await,
            Err(AppError::DiscordProtocol("unknown opcode"))
        ));
    }

    #[tokio::test]
    async fn a_cut_off_frame_is_an_error() {
        let cut = [1, 0, 0, 0, 5, 0, 0, 0, b'{'];
        assert!(matches!(
            read_frame(&mut cut.as_slice()).await,
            Err(AppError::Io(_))
        ));
    }
}
