mod index;
mod indexer;

pub use index::{LibraryDocument, LibraryIndex, SearchHit};
pub use indexer::collect_file_documents;
