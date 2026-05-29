// Como funciona: valida hashes em formato hexadecimal.
// Papel no codigo: centraliza regras de hash no dominio.

use crate::domain::error::{DomainError, DomainResult};
use std::fmt;

#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug)]
pub struct ObjectId(pub [u8; 20]);

impl AsRef<[u8]> for ObjectId {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

impl ObjectId {
    pub fn from_hex(hex: &str) -> DomainResult<Self> {
        if hex.len() != 40 {
            return Err(DomainError::InvalidHash);
        }
        let mut bytes = [0u8; 20];
        hex::decode_to_slice(hex, &mut bytes).map_err(|_| DomainError::InvalidHash)?;
        Ok(ObjectId(bytes))
    }

    pub fn from_bytes(bytes: [u8; 20]) -> Self {
        ObjectId(bytes)
    }

    pub fn as_bytes(&self) -> &[u8; 20] {
        &self.0
    }

    pub fn to_hex(&self) -> String {
        hex::encode(self.0)
    }
}

impl fmt::Display for ObjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_hex())
    }
}
