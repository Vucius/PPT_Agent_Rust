#[derive(Debug)]
pub struct WorkerPoolConfig {
    pub max_concurrent_jobs: usize,
}

impl Default for WorkerPoolConfig {
    fn default() -> Self {
        Self {
            max_concurrent_jobs: 4,
        }
    }
}

pub struct WorkerPool {
    config: WorkerPoolConfig,
}

impl WorkerPool {
    pub fn new(config: WorkerPoolConfig) -> Self {
        Self { config }
    }

    pub fn max_concurrent_jobs(&self) -> usize {
        self.config.max_concurrent_jobs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_worker_pool_config() {
        let pool = WorkerPool::new(WorkerPoolConfig::default());
        assert_eq!(pool.max_concurrent_jobs(), 4);
    }
}
