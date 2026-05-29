// Como funciona: define erros do dominio sem dependencia de IO.
// Papel no codigo: padroniza falhas de parsing e validacao.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DomainError {
    InvalidObject,
    InvalidTree,
    InvalidHash,
    InvalidRef,
    InvalidCommit,
}

impl fmt::Display for DomainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            DomainError::InvalidObject => "Objeto invalido",
            DomainError::InvalidTree => "Tree invalida",
            DomainError::InvalidHash => "Hash invalido",
            DomainError::InvalidRef => "Ref invalida",
            DomainError::InvalidCommit => "Commit invalido",
        };
        write!(f, "{}", message)
    }
}

pub(crate) type DomainResult<T> = Result<T, DomainError>;
