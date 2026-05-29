// Como funciona: utilitarios de parsing para objetos (header + payload).
// Papel no codigo: isola regras de formato fora da camada de IO.

use crate::domain::error::{DomainError, DomainResult};

// Como funciona: separa header e body, validando o tamanho declarado.
// Papel no codigo: evita duplicacao do parsing de objetos.
pub(crate) fn split_object(data: &[u8]) -> DomainResult<(String, &[u8])> {
    let null_pos = data
        .iter()
        .position(|b| *b == 0)
        .ok_or(DomainError::InvalidObject)?;
    let header = std::str::from_utf8(&data[..null_pos])
        .map_err(|_| DomainError::InvalidObject)?;

    let mut parts = header.splitn(2, ' ');
    let obj_type = parts
        .next()
        .ok_or(DomainError::InvalidObject)?;
    let size_str = parts
        .next()
        .ok_or(DomainError::InvalidObject)?;
    let declared: usize = size_str
        .parse()
        .map_err(|_| DomainError::InvalidObject)?;

    let body = &data[null_pos + 1..];
    if body.len() != declared {
        return Err(DomainError::InvalidObject);
    }

    Ok((obj_type.to_string(), body))
}
