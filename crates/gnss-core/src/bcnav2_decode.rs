//! B-CNAV2 frame decoder used to self-check the encoder.
//!
//! This is the inverse of [`crate::bcnav2`] for a clean (noise-free) frame:
//!
//! 1. verify the 24-bit preamble,
//! 2. split the 576 coded bits into 96 GF(64) symbols,
//! 3. split the systematic code into 48 information and 48 parity symbols and
//!    recompute the parity with the generator matrix (syndrome check),
//! 4. rebuild the 288 pre-FEC bits, verify CRC-24Q and parse PRN / message
//!    type / SOW.
//!
//! There is no interleaver in B-CNAV2 and the code is systematic, so no
//! de-interleaving step is required.  No error *correction* is attempted:
//! this decoder proves the encoder on a clean channel and gives a receiver
//! implementation a reference for the frame layout.

use std::fmt;

use crate::bcnav2::{
    ldpc_parity, B2A_CODE_SYMBOLS, B2A_CRC_BITS, B2A_FRAME_BITS, B2A_INFO_SYMBOLS,
    B2A_MESSAGE_BITS, B2A_MESSAGE_DATA_BITS, B2A_PREAMBLE, B2A_PREAMBLE_BITS,
};

/// Reason a frame could not be decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeError {
    /// The frame does not have exactly 600 bits.
    Length,
    /// The 24-bit preamble is not `0xE24DE8`.
    Preamble,
    /// The systematic LDPC parity symbols do not match the information.
    Parity,
    /// CRC-24Q does not cover the decoded message.
    Crc,
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            DecodeError::Length => "frame is not 600 bits",
            DecodeError::Preamble => "B-CNAV2 preamble mismatch",
            DecodeError::Parity => "B-CNAV2 LDPC parity mismatch",
            DecodeError::Crc => "B-CNAV2 CRC-24Q mismatch",
        };
        f.write_str(text)
    }
}

impl std::error::Error for DecodeError {}

/// A successfully decoded B-CNAV2 frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedBcnav2 {
    /// Satellite PRN (1..=63).
    pub svid: u8,
    /// Message type (10, 11, 30..34, 40).
    pub message_type: u8,
    /// Transmitted SOW count (unit 3 s).
    pub sow: u32,
    /// Message data bits (234 bits, without header and CRC).
    pub payload: [u8; B2A_MESSAGE_DATA_BITS],
    /// The 288 pre-FEC bits including header and CRC.
    pub info_bits: [u8; B2A_MESSAGE_BITS],
    /// The 96 GF(64) code symbols (`[info, parity]`).
    pub symbols: [u8; B2A_CODE_SYMBOLS],
}

fn bits_to_u8(bits: &[u8]) -> u8 {
    bits.iter().fold(0u8, |acc, &b| (acc << 1) | (b & 1))
}

fn bits_to_u32(bits: &[u8]) -> u32 {
    bits.iter()
        .fold(0u32, |acc, &b| (acc << 1) | u32::from(b & 1))
}

/// Decode a clean 600-bit B-CNAV2 frame.
pub fn decode_frame(frame: &[u8]) -> Result<DecodedBcnav2, DecodeError> {
    if frame.len() != B2A_FRAME_BITS {
        return Err(DecodeError::Length);
    }
    let preamble = bits_to_u32(&frame[..B2A_PREAMBLE_BITS]);
    if preamble != B2A_PREAMBLE {
        return Err(DecodeError::Preamble);
    }

    let mut symbols = [0u8; B2A_CODE_SYMBOLS];
    for (i, slot) in symbols.iter_mut().enumerate() {
        let start = B2A_PREAMBLE_BITS + i * 6;
        *slot = bits_to_u8(&frame[start..start + 6]);
    }

    let mut info = [0u8; B2A_INFO_SYMBOLS];
    info.copy_from_slice(&symbols[..B2A_INFO_SYMBOLS]);
    let parity = ldpc_parity(&info);
    if parity[..] != symbols[B2A_INFO_SYMBOLS..] {
        return Err(DecodeError::Parity);
    }

    let mut info_bits = [0u8; B2A_MESSAGE_BITS];
    for (i, &symbol) in symbols[..B2A_INFO_SYMBOLS].iter().enumerate() {
        for j in 0..6 {
            info_bits[i * 6 + j] = (symbol >> (5 - j)) & 1;
        }
    }

    let crc_start = B2A_MESSAGE_BITS - B2A_CRC_BITS;
    let crc = crate::galileo::crc24(&info_bits[..crc_start], &[]);
    if info_bits[crc_start..] != crc[..] {
        return Err(DecodeError::Crc);
    }

    let mut payload = [0u8; B2A_MESSAGE_DATA_BITS];
    payload.copy_from_slice(&info_bits[30..crc_start]);

    Ok(DecodedBcnav2 {
        svid: bits_to_u8(&info_bits[..6]),
        message_type: bits_to_u8(&info_bits[6..12]),
        sow: bits_to_u32(&info_bits[12..30]),
        payload,
        info_bits,
        symbols,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_wrong_length_and_preamble() {
        assert_eq!(decode_frame(&[0u8; 599]), Err(DecodeError::Length));
        assert_eq!(decode_frame(&[0u8; 600]), Err(DecodeError::Preamble));
    }
}
