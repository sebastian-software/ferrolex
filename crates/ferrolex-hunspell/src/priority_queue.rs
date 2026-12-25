//! A priority queue with the same order as Java's.

/// A binary heap that returns the element first that precedes the others.
///
/// It takes the same steps as Java's `PriorityQueue`. They decide which of several
/// equivalent elements comes first, and thereby what Lucene suggests.
pub(crate) struct PriorityQueue<T, P> {
    heap: Vec<T>,
    precedes: P,
}

impl<T, P: Fn(&T, &T) -> bool> PriorityQueue<T, P> {
    pub(crate) fn new(precedes: P) -> Self {
        Self {
            heap: Vec::new(),
            precedes,
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.heap.len()
    }

    pub(crate) fn peek(&self) -> Option<&T> {
        self.heap.first()
    }

    pub(crate) fn push(&mut self, element: T) {
        let mut index = self.heap.len();
        self.heap.push(element);
        while index > 0 {
            let parent = (index - 1) / 2;
            if !(self.precedes)(&self.heap[index], &self.heap[parent]) {
                break;
            }
            self.heap.swap(index, parent);
            index = parent;
        }
    }

    pub(crate) fn pop(&mut self) -> Option<T> {
        if self.heap.is_empty() {
            return None;
        }
        let first = self.heap.swap_remove(0);
        let mut index = 0;
        loop {
            let mut child = 2 * index + 1;
            if child >= self.heap.len() {
                break;
            }
            let right = child + 1;
            if right < self.heap.len() && (self.precedes)(&self.heap[right], &self.heap[child]) {
                child = right;
            }
            if !(self.precedes)(&self.heap[child], &self.heap[index]) {
                break;
            }
            self.heap.swap(index, child);
            index = child;
        }
        Some(first)
    }

    /// The remaining elements in no particular order.
    pub(crate) fn into_vec(self) -> Vec<T> {
        self.heap
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returns_elements_in_order() {
        let mut queue = PriorityQueue::new(|a: &i32, b: &i32| a < b);
        for element in [5, 1, 4, 1, 3] {
            queue.push(element);
        }
        assert_eq!((queue.len(), queue.peek()), (5, Some(&1)));
        let sorted: Vec<i32> = std::iter::from_fn(|| queue.pop()).collect();
        assert_eq!(sorted, [1, 1, 3, 4, 5]);
    }
}
