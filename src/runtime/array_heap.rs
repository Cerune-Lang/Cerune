//! 配列の領域と論理的な所有を管理します。要素のコピー・解放順は共通IRが決めます。
use std::{cell::RefCell, collections::HashMap, rc::Rc};
pub(crate) mod byte_outputs;
pub(crate) mod io_values;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ArrayError {
    AllocationSizeOverflow,
    AllocationLimitExceeded,
    AllocationFailed,
    InvalidOwnership,
    IndexOutOfBounds,
}
type Result<T> = std::result::Result<T, ArrayError>;
#[derive(Debug)]
struct Storage<T> {
    values: Vec<T>,
    length: usize,
    // Number of element slots charged to the Cerune array budget, including unused slots.
    capacity: usize,
    owners: u64,
    bytes: u64,
    alive: bool,
}
#[derive(Debug, Clone)]
pub(crate) struct ArrayValue<T> {
    id: Option<u64>,
    storage: Rc<RefCell<Storage<T>>>,
}
impl<T: Clone> ArrayValue<T> {
    pub(crate) fn len(&self) -> usize {
        self.storage.borrow().length
    }
    pub(crate) fn capacity(&self) -> usize {
        self.storage.borrow().capacity
    }
    /// 値の変換用に、初期化済み領域だけを追加コピーせず読み取ります。
    pub(crate) fn borrow_values(&self) -> Result<std::cell::Ref<'_, [T]>> {
        let storage = self.storage.borrow();
        if !storage.alive || storage.owners == 0 || storage.values.len() != storage.length {
            return Err(ArrayError::InvalidOwnership);
        }
        Ok(std::cell::Ref::map(storage, |s| s.values.as_slice()))
    }
    pub(crate) fn get(&self, index: usize) -> Result<T> {
        let s = self.storage.borrow();
        if !s.alive {
            return Err(ArrayError::InvalidOwnership);
        }
        if index >= s.length {
            return Err(ArrayError::IndexOutOfBounds);
        }
        s.values
            .get(index)
            .cloned()
            .ok_or(ArrayError::InvalidOwnership)
    }
    pub(crate) fn set(&self, index: usize, value: T) -> Result<()> {
        let mut s = self.storage.borrow_mut();
        if !s.alive {
            return Err(ArrayError::InvalidOwnership);
        }
        if index >= s.length {
            return Err(ArrayError::IndexOutOfBounds);
        }
        let slot = s
            .values
            .get_mut(index)
            .ok_or(ArrayError::InvalidOwnership)?;
        *slot = value;
        Ok(())
    }
}
#[cfg(test)]
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct ArrayCounts {
    pub allocations: usize,
    pub retains: usize,
    pub releases: usize,
    pub frees: usize,
}

// Each executor runs on its caller's thread. Count successful operations on
// allocated storage only, since empty enum payloads have no allocation ID.
#[cfg(test)]
thread_local! {
    static COUNTS: RefCell<ArrayCounts> = RefCell::default();
}

#[cfg(test)]
pub(crate) fn count_array_ops<T>(run: impl FnOnce() -> T) -> (T, ArrayCounts) {
    COUNTS.take();
    (run(), COUNTS.take())
}

pub(crate) struct ArrayHeap<T> {
    limit: u64,
    live: u64,
    next: u64,
    allocations: HashMap<u64, ArrayValue<T>>,
    #[cfg(test)]
    fail_next: bool,
}
impl<T: Clone> ArrayHeap<T> {
    pub(crate) fn new(limit: u64) -> Self {
        Self {
            limit,
            live: 0,
            next: 0,
            allocations: HashMap::new(),
            #[cfg(test)]
            fail_next: false,
        }
    }
    pub(crate) fn allocate(&mut self, length: u64, width: u64) -> Result<ArrayValue<T>> {
        let array = self.reserve(None, length, width)?;
        // Existing IR initializes exactly this many elements before publishing the array.
        array.storage.borrow_mut().length = length as usize;
        Ok(array)
    }

    fn allocate_empty(&mut self, capacity: u64, width: u64) -> Result<ArrayValue<T>> {
        let (capacity, bytes) = Self::layout(capacity, width)?;
        let live = self.live_after_growth(bytes)?;
        if capacity == 0 {
            return Ok(ArrayValue {
                id: None,
                storage: Rc::new(RefCell::new(Storage {
                    values: Vec::new(),
                    length: 0,
                    capacity: 0,
                    owners: 1,
                    bytes: 0,
                    alive: true,
                })),
            });
        }
        let mut values = Vec::new();
        self.reserve_vector(&mut values, capacity)?;
        self.allocations
            .try_reserve(1)
            .map_err(|_| ArrayError::AllocationFailed)?;
        let id = self.next;
        self.next = self
            .next
            .checked_add(1)
            .ok_or(ArrayError::AllocationFailed)?;
        let result = ArrayValue {
            id: Some(id),
            storage: Rc::new(RefCell::new(Storage {
                values,
                length: 0,
                capacity,
                owners: 1,
                bytes,
                alive: true,
            })),
        };
        self.allocations.insert(id, result.clone());
        #[cfg(test)]
        COUNTS.with_borrow_mut(|counts| counts.allocations += 1);
        self.live = live;
        Ok(result)
    }

    fn layout(capacity: u64, width: u64) -> Result<(usize, u64)> {
        let bytes = capacity
            .checked_mul(width)
            .filter(|n| *n <= i64::MAX as u64)
            .ok_or(ArrayError::AllocationSizeOverflow)?;
        let capacity = usize::try_from(capacity)
            .ok()
            .filter(|n| {
                *n <= i64::MAX as usize
                    && *n <= (isize::MAX as usize) / std::mem::size_of::<T>().max(1)
            })
            .ok_or(ArrayError::AllocationSizeOverflow)?;
        Ok((capacity, bytes))
    }

    fn live_after_growth(&self, additional: u64) -> Result<u64> {
        self.live
            .checked_add(additional)
            .filter(|n| *n <= self.limit)
            .ok_or(ArrayError::AllocationLimitExceeded)
    }

    fn reserve_vector(&mut self, values: &mut Vec<T>, capacity: usize) -> Result<()> {
        #[cfg(test)]
        if std::mem::take(&mut self.fail_next) {
            return Err(ArrayError::AllocationFailed);
        }
        values
            .try_reserve_exact(capacity - values.len())
            .map_err(|_| ArrayError::AllocationFailed)
    }

    /// Reserve a total slot count. A failed growth keeps the original owner and its budget.
    pub(crate) fn reserve(
        &mut self,
        existing: Option<&ArrayValue<T>>,
        requested: u64,
        width: u64,
    ) -> Result<ArrayValue<T>> {
        let Some(array) = existing else {
            return self.allocate_empty(requested, width);
        };
        self.validate(array)?;
        if array.id.is_none() {
            return if requested == 0 {
                Ok(array.clone())
            } else {
                self.allocate_empty(requested, width)
            };
        }
        let mut storage = array.storage.borrow_mut();
        if !storage.alive || storage.owners != 1 || storage.values.len() != storage.length {
            return Err(ArrayError::InvalidOwnership);
        }
        if requested <= storage.capacity as u64 {
            return Ok(array.clone());
        }
        let (capacity, bytes) = Self::layout(requested, width)?;
        if (storage.capacity as u64).checked_mul(width) != Some(storage.bytes) {
            return Err(ArrayError::InvalidOwnership);
        }
        let live = self.live_after_growth(bytes - storage.bytes)?;
        self.reserve_vector(&mut storage.values, capacity)?;
        storage.capacity = capacity;
        storage.bytes = bytes;
        self.live = live;
        Ok(array.clone())
    }

    fn validate(&self, value: &ArrayValue<T>) -> Result<()> {
        if let Some(id) = value.id
            && !self
                .allocations
                .get(&id)
                .is_some_and(|v| Rc::ptr_eq(&v.storage, &value.storage))
        {
            return Err(ArrayError::InvalidOwnership);
        }
        Ok(())
    }
    pub(crate) fn open_slot(&mut self, array: &ArrayValue<T>) -> Result<()> {
        self.validate(array)?;
        let mut s = array.storage.borrow_mut();
        if !s.alive || s.owners != 1 || s.values.len() != s.length || s.length >= s.capacity {
            return Err(ArrayError::InvalidOwnership);
        }
        s.length += 1;
        Ok(())
    }
    pub(crate) fn initialize(&mut self, array: &ArrayValue<T>, value: T) -> Result<()> {
        self.validate(array)?;
        let mut s = array.storage.borrow_mut();
        if !s.alive || s.owners == 0 || s.values.len() >= s.length {
            return Err(ArrayError::InvalidOwnership);
        }
        s.values.push(value);
        Ok(())
    }
    /// Copy a batch into spare slots. A full array leaves both the source and destination intact.
    pub(crate) fn extend_reserved<U>(
        &mut self,
        array: &ArrayValue<T>,
        items: &[U],
        mut convert: impl FnMut(&U) -> T,
    ) -> Result<bool> {
        self.validate(array)?;
        let mut storage = array.storage.borrow_mut();
        if !storage.alive || storage.owners != 1 || storage.values.len() != storage.length {
            return Err(ArrayError::InvalidOwnership);
        }
        if items.len() > storage.capacity - storage.length {
            return Ok(false);
        }
        for item in items {
            let value = convert(item);
            storage.values.push(value);
            storage.length += 1;
        }
        Ok(true)
    }

    pub(crate) fn retain(&mut self, array: &ArrayValue<T>) -> Result<()> {
        self.validate(array)?;
        if array.id.is_none() {
            return Ok(());
        }
        let mut s = array.storage.borrow_mut();
        if s.owners == 0 {
            return Err(ArrayError::InvalidOwnership);
        }
        s.owners = s
            .owners
            .checked_add(1)
            .ok_or(ArrayError::InvalidOwnership)?;
        #[cfg(test)]
        COUNTS.with_borrow_mut(|counts| counts.retains += 1);
        Ok(())
    }
    pub(crate) fn release_owner(&mut self, array: &ArrayValue<T>) -> Result<bool> {
        self.validate(array)?;
        if array.id.is_none() {
            return Ok(true);
        }
        let mut s = array.storage.borrow_mut();
        if s.owners == 0 || s.values.len() != s.length {
            return Err(ArrayError::InvalidOwnership);
        }
        s.owners -= 1;
        #[cfg(test)]
        COUNTS.with_borrow_mut(|counts| counts.releases += 1);
        Ok(s.owners == 0)
    }
    pub(crate) fn free(&mut self, array: &ArrayValue<T>) -> Result<()> {
        self.validate(array)?;
        let Some(id) = array.id else {
            return Ok(());
        };
        let mut s = array.storage.borrow_mut();
        if s.owners != 0 {
            return Err(ArrayError::InvalidOwnership);
        }
        self.live -= s.bytes;
        s.alive = false;
        s.values.clear();
        self.allocations.remove(&id);
        #[cfg(test)]
        COUNTS.with_borrow_mut(|counts| counts.frees += 1);
        Ok(())
    }
    #[cfg(test)]
    pub(crate) fn fail_next_allocation(&mut self) {
        self.fail_next = true;
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.live == 0 && self.allocations.is_empty()
    }
    #[cfg(test)]
    pub(crate) fn assert_empty(&self) {
        assert_eq!(self.live, 0);
        assert!(self.allocations.is_empty());
    }
}
impl<T> Drop for ArrayHeap<T> {
    fn drop(&mut self) {
        // 失敗途中の未初期化領域も、ホストへ戻る前に回収します。
        for a in self.allocations.values() {
            let mut s = a.storage.borrow_mut();
            s.alive = false;
            s.values.clear();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn budget_tracks_owners_and_reuses_freed_storage() {
        let mut heap = ArrayHeap::new(16);
        let a = heap.allocate(2, 8).unwrap();
        heap.initialize(&a, 10u64).unwrap();
        heap.initialize(&a, 20).unwrap();
        assert_eq!(
            heap.allocate(1, 8).unwrap_err(),
            ArrayError::AllocationLimitExceeded
        );
        heap.retain(&a).unwrap();
        assert!(!heap.release_owner(&a).unwrap());
        assert_eq!(a.get(1).unwrap(), 20);
        assert!(heap.release_owner(&a).unwrap());
        heap.free(&a).unwrap();
        assert_eq!(a.get(0), Err(ArrayError::InvalidOwnership));
        heap.assert_empty();
        let b = heap.allocate(1, 8).unwrap();
        heap.initialize(&b, 30).unwrap();
        assert_eq!(b.get(0).unwrap(), 30);
    }
    #[test]
    fn reserved_slots_are_charged_once_and_only_filled_elements_are_visible() {
        let mut heap = ArrayHeap::new(24);
        let a = heap.reserve(None, 3, 8).unwrap();
        assert_eq!((a.len(), a.capacity()), (0, 3));
        assert_eq!(a.get(0), Err(ArrayError::IndexOutOfBounds));
        assert_eq!(
            heap.allocate(1, 8).unwrap_err(),
            ArrayError::AllocationLimitExceeded
        );

        heap.fail_next_allocation();
        assert!(heap.extend_reserved(&a, &[10, 20], |n| *n).unwrap());
        assert!(
            !heap
                .extend_reserved(&a, &[30, 40], |_| panic!("converted a rejected batch"))
                .unwrap()
        );
        assert_eq!(&*a.borrow_values().unwrap(), &[10, 20]);
        assert!(heap.extend_reserved(&a, &[30], |n| *n).unwrap());
        assert_eq!((a.len(), a.capacity()), (3, 3));
        assert!(heap.release_owner(&a).unwrap());
        heap.free(&a).unwrap();
        heap.assert_empty();
        assert_eq!(
            heap.allocate(1, 8).unwrap_err(),
            ArrayError::AllocationFailed
        );
    }

    #[test]
    fn zero_width_capacity_counts_unused_slots() {
        let mut heap = ArrayHeap::<()>::new(0);
        let empty = heap.reserve(None, 0, 0).unwrap();
        let same = heap.reserve(Some(&empty), 0, 0).unwrap();
        assert!(Rc::ptr_eq(&empty.storage, &same.storage));
        let a = heap.reserve(Some(&empty), 2, 0).unwrap();
        assert_eq!(empty.capacity(), 0);
        assert_eq!((a.len(), a.capacity()), (0, 2));
        assert!(heap.extend_reserved(&a, &[()], |_| ()).unwrap());
        assert_eq!(a.get(1), Err(ArrayError::IndexOutOfBounds));
        assert!(heap.release_owner(&a).unwrap());
        heap.free(&a).unwrap();
        heap.assert_empty();
    }

    #[test]
    fn reserve_and_retry_preserve_elements_and_charge_only_the_added_slots() {
        let mut heap = ArrayHeap::new(32);
        let original = heap.allocate(1, 8).unwrap();
        heap.initialize(&original, 10).unwrap();
        let saved = heap.allocate(1, 8).unwrap();
        heap.initialize(&saved, original.get(0).unwrap()).unwrap();

        assert!(!heap.extend_reserved(&original, &[20], |v| *v).unwrap());
        assert_eq!(
            heap.reserve(Some(&original), 4, 8).unwrap_err(),
            ArrayError::AllocationLimitExceeded
        );
        heap.fail_next_allocation();
        let same = heap.reserve(Some(&original), 0, 8).unwrap();
        assert_eq!(same.capacity(), 1);
        assert_eq!(
            heap.reserve(Some(&original), 3, 8).unwrap_err(),
            ArrayError::AllocationFailed
        );
        assert_eq!((original.len(), original.capacity(), heap.live), (1, 1, 16));
        let grown = heap.reserve(Some(&original), 3, 8).unwrap();
        assert_eq!((grown.len(), grown.capacity(), heap.live), (1, 3, 32));
        assert!(heap.extend_reserved(&grown, &[20, 30], |v| *v).unwrap());
        assert_eq!(&*grown.borrow_values().unwrap(), &[10, 20, 30]);
        assert_eq!(&*saved.borrow_values().unwrap(), &[10]);
        for array in [&grown, &saved] {
            assert!(heap.release_owner(array).unwrap());
            heap.free(array).unwrap();
        }
        heap.assert_empty();
    }

    #[test]
    fn empty_overflow_allocation_failure_and_partial_cleanup_are_distinct() {
        let mut heap = ArrayHeap::<u64>::new(16);
        let empty = heap.allocate(0, 16).unwrap();
        assert_eq!(empty.get(0), Err(ArrayError::IndexOutOfBounds));
        assert_eq!(
            heap.allocate(i64::MAX as u64, 16).unwrap_err(),
            ArrayError::AllocationSizeOverflow
        );
        heap.fail_next = true;
        assert_eq!(
            heap.allocate(1, 8).unwrap_err(),
            ArrayError::AllocationFailed
        );
        let partial = heap.allocate(2, 8).unwrap();
        heap.initialize(&partial, 1).unwrap();
        drop(heap);
        assert_eq!(partial.get(0), Err(ArrayError::InvalidOwnership));
    }

    #[test]
    fn zero_width_and_partially_initialized_payloads_preserve_length_and_cleanup() {
        let mut heap = ArrayHeap::new(0);
        let a = heap.allocate(3, 0).unwrap();
        for _ in 0..3 {
            heap.initialize(&a, ()).unwrap();
        }
        assert_eq!(a.len(), 3);
        assert!(heap.release_owner(&a).unwrap());
        heap.free(&a).unwrap();
        heap.assert_empty();
        let payload = Rc::new(1);
        let weak = Rc::downgrade(&payload);
        let mut heap = ArrayHeap::new(16);
        let partial = heap.allocate(2, 8).unwrap();
        heap.initialize(&partial, payload).unwrap();
        drop(heap);
        assert!(weak.upgrade().is_none());
        assert_eq!(partial.get(0), Err(ArrayError::InvalidOwnership));
    }
}
