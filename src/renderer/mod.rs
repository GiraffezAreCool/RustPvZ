/*
in what order am i supposed to destroy stuff??????
*/
mod shaders;
use crate::renderer::shaders::DescriptorSets;
use crate::renderer::shaders::IndexBuffer;
use crate::renderer::shaders::Shader;
use crate::renderer::shaders::TextureMapper;
use crate::renderer::shaders::UniformBufferObject;
use crate::renderer::shaders::Vertex;
use crate::renderer::shaders::VertexBuffer;
use anyhow::Ok;
use anyhow::Result;
use anyhow::bail;
use ash::Entry;
use ash::khr;
use ash::sec;
use ash::vk;
use ash::vk::Buffer;
use ash::vk::PipelineLayout;
use cgmath::Matrix4;
use chrono;
use image;
use image::DynamicImage;
use image::GenericImageView;
use std::collections::HashMap;
use std::f32::consts::PI;
use std::ffi;
use std::io;
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::keyboard::KeyCode::KeyA;
use winit::keyboard::KeyCode::KeyD;
use winit::keyboard::KeyCode::KeyS;
use winit::keyboard::KeyCode::KeyW;
use winit::keyboard::PhysicalKey::Code;
use winit::raw_window_handle::HasDisplayHandle;
use winit::raw_window_handle::HasWindowHandle;
use winit::window::Window;
use winit::window::WindowId;

use crate::renderer;

#[derive(Clone, Copy)]
struct PhysicalDevice {
    handle: vk::PhysicalDevice,
    properties: vk::PhysicalDeviceProperties,
}

pub struct LogicalDevice {
    handle: ash::Device,
    graphics_queue: vk::Queue,
    graphics_queue_idx: u32,
    transfer_queue: vk::Queue,
    transfer_queue_idx: u32,
}

struct VulkanRenderer {
    entry: Entry,
    instance: ash::Instance,
    physical_device: PhysicalDevice,
    logical_device: LogicalDevice,
    graphics_pipeline: RendererPipeline,
}

impl VulkanRenderer {
    fn new(
        window: &RendererWindow,
        instance: ash::Instance,
        entry: ash::Entry,
        physical_device: PhysicalDevice,
    ) -> Self {
        println!("Making VulkanRenderer");
        let logical_device = Self::create_logical_device(&instance, physical_device).unwrap();
        let graphics_pipeline =
            RendererPipeline::new(&logical_device, &physical_device, &window, &instance).unwrap();
        Self {
            entry,
            instance,
            physical_device,
            logical_device,
            graphics_pipeline,
        }
    }

    fn create_logical_device(
        instance: &ash::Instance,
        physical_device: PhysicalDevice,
    ) -> Result<LogicalDevice> {
        let queue_family_prop =
            unsafe { instance.get_physical_device_queue_family_properties(physical_device.handle) };

        let mut graphics_idx = None;
        let mut transfer_idx = None;

        for (i, queue_family) in queue_family_prop.iter().enumerate() {
            if queue_family.queue_count <= 0 {
                continue;
            }

            if queue_family.queue_flags.contains(vk::QueueFlags::GRAPHICS) {
                graphics_idx = Some(i as u32);
            }
            if queue_family.queue_flags.contains(vk::QueueFlags::TRANSFER) {
                transfer_idx = Some(i as u32);
            }
        }

        let graphics_queue_idx = match graphics_idx {
            None => bail!("No graphics queue found"),
            Some(i) => i,
        };
        let transfer_queue_idx = match transfer_idx {
            None => bail!("No transfer queue found"),
            Some(i) => i,
        };

        let queue_info = vec![
            vk::DeviceQueueCreateInfo::default()
                .queue_family_index(graphics_queue_idx)
                .queue_priorities(&[1.0]),
        ];

        let handle = unsafe {
            instance.create_device(
                physical_device.handle,
                &vk::DeviceCreateInfo::default()
                    .queue_create_infos(&queue_info)
                    .enabled_extension_names(&[ash::khr::swapchain::NAME.as_ptr()])
                    .push_next(
                        &mut vk::PhysicalDeviceDynamicRenderingFeatures::default()
                            .dynamic_rendering(true),
                    )
                    .push_next(
                        &mut vk::PhysicalDeviceBufferDeviceAddressFeatures::default()
                            .buffer_device_address(true),
                    ),
                None,
            )?
        };

        let graphics_queue = unsafe { handle.get_device_queue(graphics_queue_idx, 0) };
        let transfer_queue = unsafe { handle.get_device_queue(transfer_queue_idx, 0) };

        Ok(LogicalDevice {
            handle,
            graphics_queue,
            graphics_queue_idx,
            transfer_queue,
            transfer_queue_idx,
        })
    }

    fn clean_up(&mut self) {
        self.graphics_pipeline.clean_up(&self.logical_device);
        unsafe {
            self.logical_device.handle.destroy_device(None);
        }
        println!("Destroyed logical device");
    }

    fn resize(&mut self, window: &RendererWindow) -> Result<()> {
        self.graphics_pipeline
            .swapchain
            .resize(&self.logical_device, window)?;
        Ok(())
    }
}

//impl Drop for VulkanRenderer {
//    fn drop(&mut self) {
//        self.graphics_pipeline.clean_up(&self.logical_device);
//        unsafe {
//            self.logical_device.handle.destroy_device(None);
//            self.instance.destroy_instance(None);
//        }
//    }
//}

struct RendererWindow {
    window: Window,
    surface: vk::SurfaceKHR,
    surface_instance: ash::khr::surface::Instance,
    capabilities: vk::SurfaceCapabilitiesKHR,
}

//impl Drop for RendererWindow {
//    fn drop(&mut self) {
//        unsafe { self.surface_instance.destroy_surface(self.surface, None) };
//    }
//}

pub struct Engine {
    renderer: VulkanRenderer,
    windows: HashMap<WindowId, RendererWindow>,
    primary_window_id: WindowId,
}

impl Engine {
    pub fn new(event_loop: &ActiveEventLoop) -> Result<Self> {
        println!("Making Engine");
        let primary_window = event_loop.create_window(Default::default())?;
        let primary_window_id = primary_window.id();

        primary_window.set_title("PvZ Rust");

        let entry = unsafe { ash::Entry::load().unwrap() };
        let instance = Self::create_instance(&entry, &primary_window).unwrap();
        let physical_device =
            Self::get_physical_device(&instance, &entry, &primary_window).unwrap();

        let raw_display_handle = primary_window.display_handle()?.as_raw();
        let raw_window_handle = primary_window.window_handle()?.as_raw();

        let surface = unsafe {
            ash_window::create_surface(
                &entry,
                &instance,
                raw_display_handle,
                raw_window_handle,
                None,
            )?
        };

        let surface_instance = khr::surface::Instance::new(&entry, &instance);

        let capabilities = unsafe {
            surface_instance
                .get_physical_device_surface_capabilities(physical_device.handle, surface)?
        };

        let renderer_window = RendererWindow {
            window: primary_window,
            surface,
            surface_instance,
            capabilities,
        };

        let renderer = VulkanRenderer::new(&renderer_window, instance, entry, physical_device);

        let windows = HashMap::from([(primary_window_id, renderer_window)]);
        Ok(Self {
            renderer,
            windows,
            primary_window_id,
        })
    }

    fn create_instance(entry: &ash::Entry, window: &Window) -> Result<ash::Instance> {
        let app_name = ffi::CString::new("PvZ Rust").unwrap();
        let engine_name = ffi::CString::new("Vulkan Engine").unwrap();

        let app_info = vk::ApplicationInfo::default()
            .application_name(&app_name)
            .engine_name(&engine_name)
            .application_version(vk::make_api_version(0, 1, 0, 0))
            .engine_version(vk::make_api_version(0, 1, 0, 0))
            .api_version(vk::API_VERSION_1_3);

        let raw_display_handle = window.display_handle()?.as_raw();

        let info = vk::InstanceCreateInfo::default()
            .application_info(&app_info)
            .enabled_extension_names(ash_window::enumerate_required_extensions(
                raw_display_handle,
            )?);

        let instance = unsafe { entry.create_instance(&info, None)? };

        Ok(instance)
    }

    fn get_physical_device(
        instance: &ash::Instance,
        entry: &ash::Entry,
        window: &Window,
    ) -> Result<PhysicalDevice> {
        let mut physical_devices = unsafe { instance.enumerate_physical_devices()? };

        let raw_display_handle = window.display_handle()?.as_raw();
        let raw_window_handle = window.window_handle()?.as_raw();

        let surface_extention = ash::khr::surface::Instance::new(&entry, &instance);

        let compatibility_surface = unsafe {
            ash_window::create_surface(
                &entry,
                &instance,
                raw_display_handle,
                raw_window_handle,
                None,
            )?
        };
        unsafe {
            physical_devices.retain(|device| {
                surface_extention
                    .get_physical_device_surface_support(*device, 0, compatibility_surface)
                    .unwrap_or(false)
            })
        };

        unsafe { surface_extention.destroy_surface(compatibility_surface, None) };

        let mut handle = physical_devices[0];

        for physical_device in physical_devices {
            let prop = unsafe { instance.get_physical_device_properties(physical_device) };
            if prop.device_type == vk::PhysicalDeviceType::DISCRETE_GPU {
                handle = physical_device;
                break;
            }
        }

        let properties = unsafe { instance.get_physical_device_properties(handle) };

        Ok(PhysicalDevice { handle, properties })
    }

    pub fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
        instant: std::time::Instant,
        camera: &mut Camera,
    ) {
        match event {
            WindowEvent::CloseRequested => {
                if window_id == self.primary_window_id {
                    event_loop.exit();
                } else {
                    self.windows.remove(&window_id);
                }
            }
            WindowEvent::RedrawRequested => {
                self.renderer
                    .graphics_pipeline
                    .render(
                        &self.renderer.logical_device,
                        &self.windows[&window_id],
                        instant.elapsed().as_secs_f32(),
                        camera,
                    )
                    .unwrap();
            }
            WindowEvent::Resized(_) => {
                self.renderer.resize(&self.windows[&window_id]).unwrap();
            }
            _ => {}
        }
    }

    pub fn request_redraw(&self) {
        for window in self.windows.values() {
            window.window.request_redraw();
        }
    }

    pub fn create_window(
        &mut self,
        event_loop: &ActiveEventLoop,
        attributes: winit::window::WindowAttributes,
    ) -> Result<WindowId> {
        let window = event_loop.create_window(attributes)?;
        let window_id = window.id();

        let raw_display_handle = window.display_handle()?.as_raw();
        let raw_window_handle = window.window_handle()?.as_raw();

        let surface = unsafe {
            ash_window::create_surface(
                &self.renderer.entry,
                &self.renderer.instance,
                raw_display_handle,
                raw_window_handle,
                None,
            )?
        };
        let surface_instance =
            khr::surface::Instance::new(&self.renderer.entry, &self.renderer.instance);

        let capabilities = unsafe {
            surface_instance.get_physical_device_surface_capabilities(
                self.renderer.physical_device.handle,
                surface,
            )?
        };

        let renderer_window = RendererWindow {
            window,
            surface,
            surface_instance,
            capabilities,
        };
        self.windows.insert(window_id, renderer_window);

        Ok(window_id)
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        println!("Dropping Engine");
        unsafe {
            self.renderer
                .logical_device
                .handle
                .device_wait_idle()
                .unwrap()
        };
        self.renderer.clean_up();
        for (window_id, renderer_window) in &mut self.windows {
            unsafe {
                renderer_window
                    .surface_instance
                    .destroy_surface(renderer_window.surface, None)
            };
        }
        println!("Destroyed surfaces");
        unsafe { self.renderer.instance.destroy_instance(None) };
        println!("Destroyed instace");
    }
}

struct RendererSwapchain {
    swapchain_instance: khr::swapchain::Device,
    handle: vk::SwapchainKHR,
    image_views: Vec<vk::ImageView>,
    images: Vec<vk::Image>,
    format: vk::Format,
    extent: vk::Extent2D,
    image_count: u32,
}

impl RendererSwapchain {
    fn new(
        instance: &ash::Instance,
        logical_device: &LogicalDevice,
        //physical_device: &PhysicalDevice,
        window: &RendererWindow,
    ) -> Result<Self> {
        println!("Making Swapchain");
        let format = vk::Format::B8G8R8A8_SRGB;
        let extent = window.capabilities.current_extent;

        let swapchain_instance = khr::swapchain::Device::new(&instance, &logical_device.handle);
        let image_count = 1
            .max(window.capabilities.max_image_count)
            .min(window.capabilities.min_image_count);
        let swapchain = unsafe {
            swapchain_instance.create_swapchain(
                &vk::SwapchainCreateInfoKHR::default()
                    .surface(window.surface)
                    .min_image_count(image_count)
                    .image_format(format)
                    .image_color_space(vk::ColorSpaceKHR::SRGB_NONLINEAR)
                    .image_extent(extent)
                    .image_array_layers(1)
                    .image_usage(vk::ImageUsageFlags::COLOR_ATTACHMENT)
                    .image_sharing_mode(vk::SharingMode::EXCLUSIVE)
                    .queue_family_indices(&[logical_device.graphics_queue_idx])
                    .pre_transform(window.capabilities.current_transform)
                    .composite_alpha(vk::CompositeAlphaFlagsKHR::OPAQUE)
                    .present_mode(vk::PresentModeKHR::FIFO),
                None,
            )?
        };

        let images = unsafe { swapchain_instance.get_swapchain_images(swapchain)? };

        let mut image_views: Vec<vk::ImageView> = Vec::with_capacity(images.len());

        let subresource_range = vk::ImageSubresourceRange::default()
            .aspect_mask(vk::ImageAspectFlags::COLOR)
            .base_mip_level(0)
            .level_count(1)
            .base_array_layer(0)
            .layer_count(1);
        for image in images {
            let image_view_info = vk::ImageViewCreateInfo::default()
                .image(image)
                .view_type(vk::ImageViewType::TYPE_2D)
                .format(format)
                .subresource_range(subresource_range);

            let image_view = unsafe {
                logical_device
                    .handle
                    .create_image_view(&image_view_info, None)?
            };

            image_views.push(image_view);
        }

        Ok(Self {
            swapchain_instance,
            handle: swapchain,
            image_views,
            images: Default::default(),
            format,
            extent,
            image_count,
        })
    }

    fn resize(&mut self, logical_device: &LogicalDevice, window: &RendererWindow) -> Result<()> {
        unsafe { logical_device.handle.device_wait_idle().unwrap() };
        let size = window.window.inner_size();

        self.extent = vk::Extent2D {
            width: size.width,
            height: size.height,
        };

        if self.extent.width == 0 || self.extent.height == 0 {
            return Ok(());
        }

        self.image_count = 1
            .max(window.capabilities.max_image_count)
            .min(window.capabilities.min_image_count);

        let new_swapchain = unsafe {
            self.swapchain_instance.create_swapchain(
                &vk::SwapchainCreateInfoKHR::default()
                    .surface(window.surface)
                    .min_image_count(self.image_count)
                    .image_format(self.format)
                    .image_color_space(vk::ColorSpaceKHR::SRGB_NONLINEAR)
                    .image_extent(self.extent)
                    .image_array_layers(1)
                    .image_usage(vk::ImageUsageFlags::COLOR_ATTACHMENT)
                    .image_sharing_mode(vk::SharingMode::EXCLUSIVE)
                    .pre_transform(vk::SurfaceTransformFlagsKHR::IDENTITY)
                    .composite_alpha(vk::CompositeAlphaFlagsKHR::OPAQUE)
                    .present_mode(vk::PresentModeKHR::FIFO)
                    .clipped(true)
                    .old_swapchain(self.handle),
                None,
            )?
        };

        for image_view in self.image_views.drain(..) {
            unsafe { logical_device.handle.destroy_image_view(image_view, None) };
        }
        self.images.clear();
        unsafe { self.swapchain_instance.destroy_swapchain(self.handle, None) };

        self.handle = new_swapchain;

        self.images = unsafe { self.swapchain_instance.get_swapchain_images(self.handle)? };

        for image in &self.images {
            let subresource_range = vk::ImageSubresourceRange::default()
                .aspect_mask(vk::ImageAspectFlags::COLOR)
                .base_mip_level(0)
                .level_count(1)
                .base_array_layer(0)
                .layer_count(1);

            let image_view_info = vk::ImageViewCreateInfo::default()
                .image(*image)
                .view_type(vk::ImageViewType::TYPE_2D)
                .format(self.format)
                .subresource_range(subresource_range);

            let image_view = unsafe {
                logical_device
                    .handle
                    .create_image_view(&image_view_info, None)?
            };

            self.image_views.push(image_view);
        }
        //println!("Done Resized");
        Ok(())
    }

    fn clean_up(&mut self, logical_device: &LogicalDevice) {
        println!("Destroyed sampler");
        for image_view in &self.image_views {
            unsafe { logical_device.handle.destroy_image_view(*image_view, None) };
        }
        println!("Destroyed image views");
        unsafe { self.swapchain_instance.destroy_swapchain(self.handle, None) };
        println!("Destroyed swapchain");
    }
}

//impl Drop for Shader {
//    fn drop(&mut self) {
//        unsafe {
//            self.logical_device
//                .handle
//                .destroy_shader_module(self.shader_module, None)
//        };
//    }
//}

pub struct Frame {
    pub command_buffer: vk::CommandBuffer,
    image_available_semaphore: vk::Semaphore,
    render_finished_semaphore: vk::Semaphore,
    fence: vk::Fence,
}

pub struct RendererPipeline {
    pipeline: vk::Pipeline,
    pipeline_layout: PipelineLayout,
    swapchain: RendererSwapchain,
    command_pool: vk::CommandPool,
    frames: Vec<Frame>,
    frame_index: usize,
    vertex_buffer: VertexBuffer,
    index_buffer: IndexBuffer,
    uniform_buffers: Vec<shaders::Buffer>,
    descriptor_pool: vk::DescriptorPool,
    descriptor_sets: DescriptorSets,
    texture_mapper: TextureMapper,
}

impl RendererPipeline {
    fn new(
        logical_device: &LogicalDevice,
        physical_device: &PhysicalDevice,
        window: &RendererWindow,
        instance: &ash::Instance,
    ) -> Result<Self> {
        let swapchain = RendererSwapchain::new(instance, &logical_device, window)?;
        println!("Making RendererPipeline");

        let vertex_buffer = VertexBuffer::new(logical_device, instance, physical_device)?;
        let index_buffer = IndexBuffer::new(logical_device, instance, physical_device)?;

        //glslc ./res/shaders/shader.vert -o ./res/shaders/vert.spv
        let mut vertex_code = io::Cursor::new(std::fs::read("res/shaders/vert.spv")?);
        let mut vert_shader = Shader::new(
            &logical_device,
            &*(ash::util::read_spv(&mut vertex_code)?),
            vk::ShaderStageFlags::default(),
        )?;

        let mut frag_code = io::Cursor::new(std::fs::read("res/shaders/frag.spv")?);
        let mut frag_shader = Shader::new(
            &logical_device,
            &*(ash::util::read_spv(&mut frag_code)?),
            vk::ShaderStageFlags::default(),
        )?;

        let descriptor_layout = unsafe {
            logical_device.handle.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&[
                    vk::DescriptorSetLayoutBinding::default()
                        .binding(0)
                        .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                        .descriptor_count(1)
                        .stage_flags(vk::ShaderStageFlags::VERTEX),
                    vk::DescriptorSetLayoutBinding::default()
                        .binding(1)
                        .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                        .descriptor_count(1)
                        .stage_flags(vk::ShaderStageFlags::FRAGMENT),
                ]),
                None,
            )?
        };
        let set_layouts = vec![descriptor_layout; 1];

        let pipeline_layout = unsafe {
            logical_device.handle.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default().set_layouts(&set_layouts),
                None,
            )?
        };

        let pipeline = Self::create_graphics_pipeline(
            &logical_device,
            &swapchain,
            &vert_shader,
            &frag_shader,
            pipeline_layout,
            Default::default(),
        )?;

        vert_shader.clean_up(logical_device);
        frag_shader.clean_up(logical_device);

        let command_pool = unsafe {
            logical_device.handle.create_command_pool(
                &vk::CommandPoolCreateInfo::default()
                    .queue_family_index(logical_device.graphics_queue_idx)
                    .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER),
                None,
            )?
        };

        let command_buffer_count = swapchain.image_count;

        let command_buffers = unsafe {
            logical_device.handle.allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_pool(command_pool)
                    .level(vk::CommandBufferLevel::PRIMARY)
                    .command_buffer_count(command_buffer_count),
            )?
        };

        let mut frames = Vec::with_capacity(command_buffers.len());

        for &command_buffer in command_buffers.iter() {
            unsafe {
                let image_available_semaphore = logical_device
                    .handle
                    .create_semaphore(&vk::SemaphoreCreateInfo::default(), None)?;
                let render_finished_semaphore = logical_device
                    .handle
                    .create_semaphore(&vk::SemaphoreCreateInfo::default(), None)?;
                let fence = logical_device.handle.create_fence(
                    &vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED),
                    None,
                )?;

                frames.push(Frame {
                    command_buffer,
                    image_available_semaphore,
                    render_finished_semaphore,
                    fence,
                });
            }
        }

        let uniform_buffer_size = std::mem::size_of::<UniformBufferObject>();

        let mut uniform_buffers = vec![];
        println!("Making UniformBuffer");
        for _ in 0..swapchain.image_count {
            uniform_buffers.push(shaders::Buffer::new(
                logical_device,
                instance,
                physical_device,
                vk::BufferUsageFlags::UNIFORM_BUFFER,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
                uniform_buffer_size as u64,
            )?);
        }

        let descriptor_pool = unsafe {
            logical_device.handle.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .max_sets(swapchain.image_count)
                    .pool_sizes(&[
                        vk::DescriptorPoolSize::default()
                            .ty(vk::DescriptorType::UNIFORM_BUFFER)
                            .descriptor_count(swapchain.image_count),
                        vk::DescriptorPoolSize::default()
                            .ty(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                            .descriptor_count(swapchain.image_count),
                    ]),
                None,
            )?
        };

        let mut texture_mapper = TextureMapper::new(logical_device)?;
        texture_mapper.add_image(instance, logical_device, physical_device, command_pool)?;

        let descriptor_sets = shaders::DescriptorSets::new(
            &logical_device,
            descriptor_pool,
            descriptor_layout,
            swapchain.image_count as usize,
            &uniform_buffers,
            texture_mapper.image_views[0],
            texture_mapper.sampler,
        )?;

        unsafe {
            logical_device
                .handle
                .destroy_descriptor_set_layout(descriptor_layout, None)
        };
        println!("Destroyed descriptor layout");

        Ok(Self {
            pipeline_layout,
            pipeline,
            swapchain,
            command_pool,
            frames,
            frame_index: 0,
            vertex_buffer,
            index_buffer,
            uniform_buffers,
            descriptor_pool,
            descriptor_sets,
            texture_mapper,
        })
    }

    fn increment_frame_index(&mut self) {
        //self.frame_index = 0;
        self.frame_index = (self.frame_index + 1) % self.swapchain.image_count as usize
    }

    fn render(
        &mut self,
        logical_device: &LogicalDevice,
        window: &RendererWindow,
        elapsed_time: f32,
        camera: &mut Camera,
    ) -> Result<()> {
        //println!("Rendering...");
        //println!("{}", self.frame_index);
        self.increment_frame_index();
        let frame = &self.frames[self.frame_index];
        camera.orthographic(
            -(self.swapchain.extent.width as f32) / (self.swapchain.extent.height as f32),
            (self.swapchain.extent.width as f32) / (self.swapchain.extent.height as f32),
            -1.0,
            1.0,
            0.1,
            100.0,
        );

        unsafe {
            logical_device
                .handle
                .wait_for_fences(&[frame.fence], true, u64::MAX)?;

            logical_device.handle.reset_fences(&[frame.fence])?;

            //println!("{:?}", logical_device.handle.get_fence_status(frame.fence));

            let (image_index, is_suboptimal) =
                self.swapchain.swapchain_instance.acquire_next_image(
                    self.swapchain.handle,
                    u64::MAX,
                    frame.image_available_semaphore,
                    vk::Fence::null(),
                )?;

            if is_suboptimal {
                self.swapchain.resize(logical_device, window).unwrap();
            }

            self.update_uniform_buffer(
                &logical_device,
                self.frame_index,
                elapsed_time,
                camera.clone(),
            )?;

            logical_device
                .handle
                .reset_command_buffer(frame.command_buffer, vk::CommandBufferResetFlags::empty())?;

            logical_device.handle.begin_command_buffer(
                frame.command_buffer,
                &vk::CommandBufferBeginInfo::default(),
            )?;

            logical_device.handle.cmd_set_viewport(
                frame.command_buffer,
                0,
                &[vk::Viewport::default()
                    .width(self.swapchain.extent.width as f32)
                    .height(self.swapchain.extent.height as f32)],
            );

            logical_device.handle.cmd_bind_vertex_buffers(
                frame.command_buffer,
                0,
                &[self.vertex_buffer.handle],
                &[0_u64],
            );

            logical_device.handle.cmd_bind_index_buffer(
                frame.command_buffer,
                self.index_buffer.handle,
                0,
                vk::IndexType::UINT32,
            );

            logical_device.handle.cmd_set_scissor(
                frame.command_buffer,
                0,
                &[vk::Rect2D::default().extent(self.swapchain.extent)],
            );

            logical_device.handle.cmd_copy_buffer(
                frame.command_buffer,
                self.vertex_buffer.staging_buffer.handle,
                self.vertex_buffer.handle,
                &[vk::BufferCopy::default().size(self.vertex_buffer.buffer_size)],
            );

            logical_device.handle.cmd_copy_buffer(
                frame.command_buffer,
                self.index_buffer.staging_buffer.handle,
                self.index_buffer.handle,
                &[vk::BufferCopy::default().size(self.index_buffer.buffer_size)],
            );

            logical_device.handle.cmd_bind_pipeline(
                frame.command_buffer,
                vk::PipelineBindPoint::GRAPHICS,
                self.pipeline,
            );
            logical_device.handle.cmd_bind_descriptor_sets(
                frame.command_buffer,
                vk::PipelineBindPoint::GRAPHICS,
                self.pipeline_layout,
                0,
                &[self.descriptor_sets.handle[self.frame_index]],
                &[],
            );

            let subresource_range = vk::ImageSubresourceRange::default()
                .aspect_mask(vk::ImageAspectFlags::COLOR)
                .base_mip_level(0)
                .level_count(1)
                .base_array_layer(0)
                .layer_count(1);

            //https://lowleveldive.com for dynamic rendering flow chart thingy

            logical_device.handle.cmd_pipeline_barrier(
                frame.command_buffer,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
                vk::DependencyFlags::default(),
                &[],
                &[],
                &[vk::ImageMemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::empty())
                    .dst_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
                    .old_layout(vk::ImageLayout::UNDEFINED)
                    .new_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .image(self.swapchain.images[image_index as usize])
                    .subresource_range(subresource_range)],
            );

            logical_device.handle.cmd_begin_rendering(
                frame.command_buffer,
                &vk::RenderingInfo::default()
                    .layer_count(1)
                    .color_attachments(&[vk::RenderingAttachmentInfo::default()
                        .image_view(self.swapchain.image_views[image_index as usize])
                        .image_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
                        .clear_value(vk::ClearValue {
                            color: vk::ClearColorValue {
                                float32: [0.0, 0.0, 0.0, 1.0],
                            },
                        })
                        .load_op(vk::AttachmentLoadOp::CLEAR)
                        .store_op(vk::AttachmentStoreOp::STORE)])
                    .render_area(vk::Rect2D::default().extent(self.swapchain.extent)),
            );

            logical_device.handle.cmd_draw_indexed(
                frame.command_buffer,
                self.index_buffer.index_length,
                1,
                0,
                0,
                0,
            );

            logical_device
                .handle
                .cmd_end_rendering(frame.command_buffer);

            logical_device.handle.cmd_pipeline_barrier(
                frame.command_buffer,
                vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
                vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                vk::DependencyFlags::default(),
                &[],
                &[],
                &[vk::ImageMemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
                    .dst_access_mask(vk::AccessFlags::empty())
                    .old_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
                    .new_layout(vk::ImageLayout::PRESENT_SRC_KHR)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .image(self.swapchain.images[image_index as usize])
                    .subresource_range(subresource_range)],
            );

            logical_device
                .handle
                .end_command_buffer(frame.command_buffer)?;

            logical_device
                .handle
                .queue_submit(
                    logical_device.graphics_queue,
                    &[vk::SubmitInfo::default()
                        .wait_semaphores(&[frame.image_available_semaphore])
                        .wait_dst_stage_mask(&[vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT])
                        .command_buffers(&[frame.command_buffer])
                        .signal_semaphores(&[frame.render_finished_semaphore])],
                    frame.fence,
                )
                .unwrap();

            self.swapchain.swapchain_instance.queue_present(
                logical_device.graphics_queue,
                &vk::PresentInfoKHR::default()
                    .wait_semaphores(&[frame.render_finished_semaphore])
                    .swapchains(&[self.swapchain.handle])
                    .image_indices(&[image_index]),
            )?;
        };

        Ok(())
    }
    fn update_uniform_buffer(
        &self,
        logical_device: &LogicalDevice,
        frame_index: usize,
        elapsed_time: f32,
        camera: Camera,
    ) -> Result<()> {
        let uniform_buffer_objects = [UniformBufferObject {
            model: Matrix4::new(
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 1.0,
            ),
            view: camera.transform,
            proj: camera.projection,
        }];

        let buffer_size =
            (std::mem::size_of::<UniformBufferObject>() * uniform_buffer_objects.len()) as u64;

        unsafe {
            let data_ptr = logical_device
                .handle
                .map_memory(
                    self.uniform_buffers[frame_index].buffer_memory,
                    0,
                    buffer_size,
                    vk::MemoryMapFlags::empty(),
                )
                .expect("Failed to Map Memory")
                as *mut UniformBufferObject;

            data_ptr.copy_from_nonoverlapping(
                uniform_buffer_objects.as_ptr(),
                uniform_buffer_objects.len(),
            );

            logical_device
                .handle
                .unmap_memory(self.uniform_buffers[frame_index].buffer_memory);
        }
        Ok(())
    }

    fn create_graphics_pipeline(
        logical_device: &LogicalDevice,
        swapchain: &RendererSwapchain,
        vert_shader: &Shader,
        frag_shader: &Shader,
        pipeline_layout: PipelineLayout,
        pipeline_cache: vk::PipelineCache,
    ) -> Result<vk::Pipeline> {
        let entry_point = std::ffi::CString::new("main")?;

        let binding_description = Vertex::get_binding_descriptions();
        let attribute_description = Vertex::get_attribute_descriptions();

        let graphics_pipeline = unsafe {
            logical_device
                .handle
                .create_graphics_pipelines(
                    pipeline_cache,
                    &[vk::GraphicsPipelineCreateInfo::default()
                        .stages(&[
                            vk::PipelineShaderStageCreateInfo::default()
                                .stage(vk::ShaderStageFlags::VERTEX)
                                .module(vert_shader.shader_module)
                                .name(&entry_point),
                            vk::PipelineShaderStageCreateInfo::default()
                                .stage(vk::ShaderStageFlags::FRAGMENT)
                                .module(frag_shader.shader_module)
                                .name(&entry_point),
                        ])
                        .vertex_input_state(
                            &&vk::PipelineVertexInputStateCreateInfo::default()
                                .flags(vk::PipelineVertexInputStateCreateFlags::empty())
                                .vertex_attribute_descriptions(&attribute_description)
                                .vertex_binding_descriptions(&binding_description),
                        )
                        .input_assembly_state(
                            &vk::PipelineInputAssemblyStateCreateInfo::default()
                                .flags(vk::PipelineInputAssemblyStateCreateFlags::empty())
                                .topology(vk::PrimitiveTopology::TRIANGLE_LIST),
                        )
                        .viewport_state(
                            &vk::PipelineViewportStateCreateInfo::default()
                                .viewports(&[vk::Viewport::default()
                                    .width(swapchain.extent.width as f32)
                                    .height(swapchain.extent.height as f32)
                                    .max_depth(1.0)])
                                .scissors(&[vk::Rect2D::default().extent(swapchain.extent)]),
                        )
                        .rasterization_state(
                            &vk::PipelineRasterizationStateCreateInfo::default()
                                .polygon_mode(vk::PolygonMode::FILL)
                                .cull_mode(vk::CullModeFlags::NONE)
                                .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
                                .line_width(1.0),
                        )
                        .multisample_state(
                            &vk::PipelineMultisampleStateCreateInfo::default()
                                .rasterization_samples(vk::SampleCountFlags::TYPE_1),
                        )
                        .color_blend_state(
                            &vk::PipelineColorBlendStateCreateInfo::default().attachments(&[
                                vk::PipelineColorBlendAttachmentState::default()
                                    .color_write_mask(vk::ColorComponentFlags::RGBA)
                                    .blend_enable(false),
                            ]),
                        )
                        .dynamic_state(
                            &vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&[
                                vk::DynamicState::VIEWPORT,
                                vk::DynamicState::SCISSOR,
                            ]),
                        )
                        .layout(pipeline_layout)
                        .push_next(
                            &mut vk::PipelineRenderingCreateInfo::default()
                                .color_attachment_formats(&[swapchain.format]),
                        )],
                    None,
                )
                .unwrap()
                .into_iter()
                .next()
                .unwrap()
        };

        Ok(graphics_pipeline)
    }

    pub fn single_command(
        logical_device: &LogicalDevice,
        command_pool: vk::CommandPool,
    ) -> Result<vk::CommandBuffer> {
        let command_buffer = unsafe {
            logical_device.handle.allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_buffer_count(1)
                    .command_pool(command_pool),
            )?[0]
        };

        unsafe {
            logical_device.handle.begin_command_buffer(
                command_buffer,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )?;
        }

        Ok(command_buffer)
    }

    pub fn end_single_command(
        logical_device: &LogicalDevice,
        command_buffer: vk::CommandBuffer,
    ) -> Result<()> {
        unsafe {
            logical_device.handle.end_command_buffer(command_buffer)?;

            logical_device.handle.queue_submit(
                logical_device.graphics_queue,
                &[vk::SubmitInfo::default().command_buffers(&[command_buffer])],
                vk::Fence::null(),
            )?;

            logical_device
                .handle
                .queue_wait_idle(logical_device.graphics_queue)?;
        }
        Ok(())
    }

    fn clean_up(&mut self, logical_device: &LogicalDevice) {
        unsafe {
            self.texture_mapper.clean_up(logical_device);
            logical_device
                .handle
                .destroy_descriptor_pool(self.descriptor_pool, None);
            println!("Destroyed descriptor pool");
            self.uniform_buffers.drain(..).for_each(|mut buffer| {
                buffer.clean_up(&logical_device);
            });
            println!("Destroyed Uniform buffers");
            self.frames.drain(..).for_each(|frame| {
                logical_device
                    .handle
                    .destroy_semaphore(frame.image_available_semaphore, None);
                logical_device
                    .handle
                    .destroy_semaphore(frame.render_finished_semaphore, None);
                logical_device.handle.destroy_fence(frame.fence, None);
                logical_device
                    .handle
                    .free_command_buffers(self.command_pool, &[frame.command_buffer]);
            });
            println!("Destroyed frames");
            logical_device
                .handle
                .destroy_command_pool(self.command_pool, None);
            println!("Destroyed commandPool");
            logical_device.handle.destroy_pipeline(self.pipeline, None);
            println!("Destroyed pipeline");
            logical_device
                .handle
                .destroy_pipeline_layout(self.pipeline_layout, None);
            println!("Destroyed pipeline layout");
        }
        self.index_buffer.clean_up(logical_device);
        self.vertex_buffer.clean_up(logical_device);
        self.swapchain.clean_up(logical_device);
    }
}

#[derive(Clone, Copy)]
pub struct Camera {
    pub transform: Matrix4<f32>,
    pub projection: Matrix4<f32>,
}

impl Camera {
    pub fn new(left: f32, right: f32, bottom: f32, top: f32, far: f32, near: f32) -> Result<Self> {
        let projection = Matrix4::new(
            2.0 / (right - left),
            0.0,
            0.0,
            0.0,
            0.0,
            2.0 / (top - bottom),
            0.0,
            0.0,
            0.0,
            0.0,
            1.0 / (far - near),
            0.0,
            -(right + left) / (right - left),
            -(top + bottom) / (right - left),
            -near / (far - near),
            1.0,
        );

        let transform = Matrix4::new(
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        );
        Ok(Self {
            transform,
            projection,
        })
    }

    pub fn orthographic(
        &mut self,
        left: f32,
        right: f32,
        bottom: f32,
        top: f32,
        far: f32,
        near: f32,
    ) {
        //https://www.youtube.com/watch?v=U0_ONQQ5ZNM
        self.projection = Matrix4::new(
            2.0 / (right - left),
            0.0,
            0.0,
            0.0,
            0.0,
            2.0 / (top - bottom),
            0.0,
            0.0,
            0.0,
            0.0,
            1.0 / (far - near),
            0.0,
            -(right + left) / (right - left),
            -(top + bottom) / (right - left),
            -near / (far - near),
            1.0,
        );
    }

    pub fn move_position(&mut self, dx: f32, dy: f32, dz: f32) {
        self.transform = self.transform
            * Matrix4::new(
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, dx, dy, dz, 1.0,
            )
    }
}

fn rotate_2d(theta: f32) -> Result<Matrix4<f32>> {
    Ok(Matrix4::new(
        theta.cos(),
        theta.sin(),
        0.0,
        0.0,
        -theta.sin(),
        theta.cos(),
        0.0,
        0.0,
        0.0,
        0.0,
        1.0,
        0.0,
        0.0,
        0.0,
        0.0,
        1.0,
    ))
}

fn transform_2d(dx: f32, dy: f32) -> Result<Matrix4<f32>> {
    Ok(Matrix4::new(
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, dx, dy, 0.0, 1.0,
    ))
}

fn scale_2d(scale: f32) -> Result<Matrix4<f32>> {
    Ok(Matrix4::new(
        scale, 0.0, 0.0, 0.0, 0.0, scale, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ))
}
