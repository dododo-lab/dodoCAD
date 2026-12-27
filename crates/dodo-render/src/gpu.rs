use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum RenderError {
    #[error("사용할 수 있는 GPU 어댑터가 없습니다: {0}")]
    Adapter(String),
    #[error("GPU 장치를 만들 수 없습니다: {0}")]
    Device(String),
    #[error("화면 표면 오류: {0}")]
    Surface(String),
    #[error("GPU 결과를 읽을 수 없습니다: {0}")]
    Readback(String),
}

#[derive(Debug, Clone, Copy)]
pub struct GpuOptions {
    /// 지원되면 4x MSAA를 사용한다.
    pub msaa: bool,
}

impl Default for GpuOptions {
    fn default() -> Self {
        Self { msaa: true }
    }
}

/// 장치와 큐. 검증 오류나 장치 손실은 플래그로 남겨 렌더 스레드가 복구하게 한다.
pub struct Gpu {
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub options: GpuOptions,
    broken: Arc<AtomicBool>,
}

pub fn create_instance_with_backends(backends: wgpu::Backends) -> wgpu::Instance {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = backends;
    wgpu::Instance::new(desc)
}

pub fn create_instance() -> wgpu::Instance {
    #[cfg(target_os = "android")]
    {
        // Android에서는 단일 인스턴스에 VULKAN|GL을 함께 켜면 같은 ANativeWindow에 두 API가 동시에 연결되어
        // BufferQueueProducer 충돌(EGL_BAD_ALLOC)이 발생한다. Vulkan 단독으로 우선 시도하고 없으면 GL 단독으로 내린다.
        let vk = create_instance_with_backends(wgpu::Backends::VULKAN);
        let adapters = pollster::block_on(vk.enumerate_adapters(wgpu::Backends::VULKAN));
        log::info!("Android Vulkan 어댑터 수: {}", adapters.len());
        for a in &adapters {
            let info = a.get_info();
            log::info!("  - Vulkan 어댑터: {} ({:?})", info.name, info.device_type);
        }
        if !adapters.is_empty() {
            return vk;
        }
        log::info!("Vulkan 어댑터가 없어 GLES 단독 인스턴스로 전환합니다");
        return create_instance_with_backends(wgpu::Backends::GL);
    }
    #[cfg(not(target_os = "android"))]
    {
        create_instance_with_backends(wgpu::Backends::VULKAN | wgpu::Backends::METAL | wgpu::Backends::GL)
    }
}

impl Gpu {
    pub fn new(
        instance: &wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
        options: GpuOptions,
    ) -> Result<Self, RenderError> {
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: surface,
            ..Default::default()
        }))
        .map_err(|e| RenderError::Adapter(e.to_string()))?;
        let info = adapter.get_info();
        log::info!("GPU 어댑터 선택: {} ({:?})", info.name, info.backend);
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("dodoCAD"),
            // 컴퓨트/스토리지를 쓰지 않으므로 GLES 3.0·WebGL2 등급 한도만 요구해 구형·에뮬레이터 GPU에서도 동작하게 한다.
            required_limits: wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        }))
        .map_err(|e| RenderError::Device(e.to_string()))?;
        let broken = Arc::new(AtomicBool::new(false));
        let flag = broken.clone();
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
            log::error!("GPU 오류: {e}");
            flag.store(true, Ordering::Release);
        }));
        let flag = broken.clone();
        device.set_device_lost_callback(move |reason, message| {
            if reason != wgpu::DeviceLostReason::Destroyed {
                log::error!("GPU 장치 손실: {message}");
                flag.store(true, Ordering::Release);
            }
        });
        Ok(Self { adapter, device, queue, options, broken })
    }

    /// 검증 오류·메모리 부족·장치 손실이 있었으면 참.
    pub fn is_broken(&self) -> bool {
        self.broken.load(Ordering::Acquire)
    }

    pub(crate) fn supports(&self, format: wgpu::TextureFormat, samples: u32) -> bool {
        let f = self.adapter.get_texture_format_features(format);
        f.allowed_usages.contains(wgpu::TextureUsages::RENDER_ATTACHMENT) && f.flags.sample_count_supported(samples)
    }

    pub fn max_texture_size(&self) -> u32 {
        self.device.limits().max_texture_dimension_2d
    }
}
