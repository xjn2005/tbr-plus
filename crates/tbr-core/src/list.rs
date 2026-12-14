pub trait Listable {
    fn title(&self) -> &str;
    fn id(&self) -> usize;
}

impl Listable for (&str, usize) {
    #[inline]
    fn title(&self) -> &str {
        self.0
    }

    #[inline]
    fn id(&self) -> usize {
        self.1
    }
}

pub struct ListIterator<F, T>
where
    F: Fn(usize) -> Option<T>,
{
    index: usize,
    mapper: F,
}

impl<F, T> ListIterator<F, T>
where
    F: Fn(usize) -> Option<T>,
{
    pub fn new(mapper: F) -> Self {
        ListIterator { index: 0, mapper }
    }
}

impl<F, T> Iterator for ListIterator<F, T>
where
    F: Fn(usize) -> Option<T>,
{
    type Item = T;

    fn next(&mut self) -> Option<Self::Item> {
        let ret = (self.mapper)(self.index)?;
        self.index += 1;
        Some(ret)
    }
}
