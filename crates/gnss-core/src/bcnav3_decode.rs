//! B-CNAV3 frame decoder used to self-check the encoder.
//!
//! This is the inverse of [`crate::bcnav3`] for a clean (noise-free) frame:
//!
//! 1. verify the 16-bit preamble `0xEB90`,
//! 2. read the 6-bit PRN and skip the 6 reserved bits,
//! 3. split the 972 coded bits into 162 GF(64) symbols,
//! 4. split the systematic code into 81 information and 81 parity symbols and
//!    recompute the parity with the generator matrix (syndrome check),
//! 5. rebuild the 486 pre-FEC bits, verify CRC-24Q and parse MesType / SOW.
//!
//! There is no interleaver and the code is systematic, so no de-interleaving
//! step is required.  No error *correction* is attempted: this decoder proves
//! the encoder on a clean channel and gives a receiver implementation a
//! reference for the frame layout.

use std::fmt;

use crate::bcnav3::{
    ldpc_parity, B2B_CODE_SYMBOLS, B2B_CRC_BITS, B2B_FRAME_SYMBOLS, B2B_INFO_BITS,
    B2B_INFO_SYMBOLS, B2B_MESSAGE_DATA_BITS, B2B_PREAMBLE, B2B_PREAMBLE_BITS, B2B_PRN_BITS,
    B2B_RESERVED_BITS,
};

/// Reason a frame could not be decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeError {
    /// The frame does not have exactly 1000 bits.
    Length,
    /// The 16-bit preamble is not `0xEB90`.
    Preamble,
    /// The systematic LDPC parity symbols do not match the information.
    Parity,
    /// CRC-24Q does not cover the decoded message.
    Crc,
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            DecodeError::Length => "frame is not 1000 bits",
            DecodeError::Preamble => "B-CNAV3 preamble mismatch",
            DecodeError::Parity => "B-CNAV3 LDPC parity mismatch",
            DecodeError::Crc => "B-CNAV3 CRC-24Q mismatch",
        };
        f.write_str(text)
    }
}

impl std::error::Error for DecodeError {}

/// A successfully decoded B-CNAV3 frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedBcnav3 {
    /// Satellite PRN from the frame header (1..=63).
    pub prn: u8,
    /// Message type (10, 30 or 40).
    pub message_type: u8,
    /// Transmitted SOW count (unit 1 s).
    pub sow: u32,
    /// Message data bits (436 bits, without MesType, SOW and CRC).
    pub payload: [u8; B2B_MESSAGE_DATA_BITS],
    /// The 486 pre-FEC bits including MesType, SOW and CRC.
    pub info_bits: [u8; B2B_INFO_BITS],
    /// The 162 GF(64) code symbols (`[info, parity]`).
    pub symbols: [u8; B2B_CODE_SYMBOLS],
}

fn bits_to_u8(bits: &[u8]) -> u8 {
    bits.iter().fold(0u8, |acc, &b| (acc << 1) | (b & 1))
}

fn bits_to_u32(bits: &[u8]) -> u32 {
    bits.iter()
        .fold(0u32, |acc, &b| (acc << 1) | u32::from(b & 1))
}

/// Decode a clean 1000-bit B-CNAV3 frame.
pub fn decode_frame(frame: &[u8]) -> Result<DecodedBcnav3, DecodeError> {
    if frame.len() != B2B_FRAME_SYMBOLS {
        return Err(DecodeError::Length);
    }
    let preamble = bits_to_u32(&frame[..B2B_PREAMBLE_BITS]);
    if preamble != B2B_PREAMBLE {
        return Err(DecodeError::Preamble);
    }
    let prn = bits_to_u8(&frame[B2B_PREAMBLE_BITS..B2B_PREAMBLE_BITS + B2B_PRN_BITS]);

    let symbol_start = B2B_PREAMBLE_BITS + B2B_PRN_BITS + B2B_RESERVED_BITS;
    let mut symbols = [0u8; B2B_CODE_SYMBOLS];
    for (i, slot) in symbols.iter_mut().enumerate() {
        let start = symbol_start + i * 6;
        *slot = bits_to_u8(&frame[start..start + 6]);
    }

    let mut info = [0u8; B2B_INFO_SYMBOLS];
    info.copy_from_slice(&symbols[..B2B_INFO_SYMBOLS]);
    let parity = ldpc_parity(&info);
    if parity[..] != symbols[B2B_INFO_SYMBOLS..] {
        return Err(DecodeError::Parity);
    }

    let mut info_bits = [0u8; B2B_INFO_BITS];
    for (i, &symbol) in symbols[..B2B_INFO_SYMBOLS].iter().enumerate() {
        for j in 0..6 {
            info_bits[i * 6 + j] = (symbol >> (5 - j)) & 1;
        }
    }

    let crc_start = B2B_INFO_BITS - B2B_CRC_BITS;
    let crc = crate::galileo::crc24(&info_bits[..crc_start], &[]);
    if info_bits[crc_start..] != crc[..] {
        return Err(DecodeError::Crc);
    }

    let mut payload = [0u8; B2B_MESSAGE_DATA_BITS];
    payload.copy_from_slice(&info_bits[26..crc_start]);

    Ok(DecodedBcnav3 {
        prn,
        message_type: bits_to_u8(&info_bits[..6]),
        sow: bits_to_u32(&info_bits[6..26]),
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
        assert_eq!(decode_frame(&[0u8; 999]), Err(DecodeError::Length));
        assert_eq!(decode_frame(&[0u8; 1000]), Err(DecodeError::Preamble));
    }
}
