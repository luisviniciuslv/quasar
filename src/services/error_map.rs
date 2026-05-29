// Como funciona: converte erros de dominio para io::Error nos services.
// Papel no codigo: mantem io::Error na borda da aplicacao.

use std::io;
use crate::domain::error::DomainError;

pub(crate) fn domain_error_to_io(err: DomainError) -> io::Error {
    let kind = match err {
        DomainError::InvalidHash | DomainError::InvalidRef => io::ErrorKind::InvalidInput,
        DomainError::InvalidObject | DomainError::InvalidTree | DomainError::InvalidCommit => {
            io::ErrorKind::InvalidData
        }
    };
    io::Error::new(kind, err.to_string())
}
