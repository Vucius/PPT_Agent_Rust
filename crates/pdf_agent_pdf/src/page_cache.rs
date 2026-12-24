use pdf_agent_core::providers::traits::PageImage;
use std::collections::HashMap;

pub struct PageCache {
    cache: HashMap<(usize, u32), PageImage>,
    max_entries: usize,
    access_order: Vec<(usize, u32)>,
}

impl PageCache {
    pub fn new(max_entries: usize) -> Self {
        Self {
            cache: HashMap::new(),
            max_entries,
            access_order: Vec::new(),
        }
    }

    pub fn get(&mut self, page_index: usize, dpi: u32) -> Option<&PageImage> {
        let key = (page_index, dpi);
        if self.cache.contains_key(&key) {
            // Move to back of access order
            if let Some(pos) = self.access_order.iter().position(|k| k == &key) {
                self.access_order.remove(pos);
            }
            self.access_order.push(key);
            self.cache.get(&key)
        } else {
            None
        }
    }

    pub fn insert(&mut self, page_index: usize, dpi: u32, image: PageImage) {
        let key = (page_index, dpi);
        if self.cache.len() >= self.max_entries && !self.cache.contains_key(&key) {
            if !self.access_order.is_empty() {
                let oldest = self.access_order.remove(0);
                self.cache.remove(&oldest);
            }
        }

        if let Some(pos) = self.access_order.iter().position(|k| k == &key) {
            self.access_order.remove(pos);
        }
        self.access_order.push(key);
        self.cache.insert(key, image);
    }

    pub fn clear(&mut self) {
        self.cache.clear();
        self.access_order.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_page_cache_lru() {
        let mut cache = PageCache::new(2);
        let img1 = PageImage { width: 1, height: 1, bytes: vec![0] };
        let img2 = PageImage { width: 2, height: 2, bytes: vec![0] };
        let img3 = PageImage { width: 3, height: 3, bytes: vec![0] };

        cache.insert(0, 150, img1);
        cache.insert(1, 150, img2);
        assert!(cache.get(0, 150).is_some());

        cache.insert(2, 150, img3);
        // Page 1 should be evicted (page 0 was accessed and moved to back)
        assert!(cache.get(0, 150).is_some());
        assert!(cache.get(1, 150).is_none());
        assert!(cache.get(2, 150).is_some());
    }
}
