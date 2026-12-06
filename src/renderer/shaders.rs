//maybe change the name of this file but idk what to
use crate::renderer::Frame;
use crate::renderer::LogicalDevice;
use crate::renderer::PhysicalDevice;
use crate::renderer::RendererPipeline;
use crate::renderer::shaders;
use anyhow;
use anyhow::Ok;
use anyhow::Result;
use ash::Instance;
use ash::vk;
use ash::vk::DeviceMemory;
use ash::vk::Image;
use cgmath::{Deg, Matrix4, Point3, Vector3};
use image;
use image::GenericImageView;
use memoffset::offset_of;

pub struct Shader {
    pub shader_module: vk::ShaderModule,
    pub stage: vk::ShaderStageFlags,
}

impl Shader {
    pub fn new(
        logical_device: &LogicalDevice,
        code: &[u32],
        stage: vk::ShaderStageFlags,
    ) -> Result<Self> {
        let shader_module_info = vk::ShaderModuleCreateInfo::default().code(code);

        let shader_module = unsafe {
            logical_device
                .handle
                .create_shader_module(&shader_module_info, None)?
        };

        Ok(Shader {
            shader_module,
            stage,
        })
    }

    pub fn clean_up(&mut self, logical_device: &LogicalDevice) {
        unsafe {
            logical_device
                .handle
                .destroy_shader_module(self.shader_module, None)
        };
        println!("Destroyed shader module");
    }
}

const VERTICES_DATA: [Vertex; 4] = [
    Vertex {
        position: [-0.5, -0.5],
        colour: [1.0, 0.0, 0.0],
        texture_coord: [1.0, 0.0],
    },
    Vertex {
        position: [0.5, -0.5],
        colour: [0.0, 1.0, 0.0],
        texture_coord: [0.0, 0.0],
    },
    Vertex {
        position: [0.5, 0.5],
        colour: [0.0, 0.0, 1.0],
        texture_coord: [0.0, 1.0],
    },
    Vertex {
        position: [-0.5, 0.5],
        colour: [1.0, 1.0, 1.0],
        texture_coord: [1.0, 1.0],
    },
];
const INDICES_DATA: [u32; 6] = [0, 1, 2, 2, 3, 0];

const IMAGE_PATH: &str = "res/textures/peashootertest2.jpeg";

pub struct Vertex {
    position: [f32; 2],
    colour: [f32; 3],
    texture_coord: [f32; 2],
}

impl Vertex {
    pub fn get_binding_descriptions() -> [vk::VertexInputBindingDescription; 1] {
        [vk::VertexInputBindingDescription {
            binding: 0,
            stride: std::mem::size_of::<Self>() as u32,
            input_rate: vk::VertexInputRate::VERTEX,
        }]
    }

    pub fn get_attribute_descriptions() -> [vk::VertexInputAttributeDescription; 3] {
        [
            vk::VertexInputAttributeDescription {
                binding: 0,
                location: 0,
                format: vk::Format::R32G32_SFLOAT,
                offset: offset_of!(Self, position) as u32,
            },
            vk::VertexInputAttributeDescription {
                binding: 0,
                location: 1,
                format: vk::Format::R32G32B32_SFLOAT,
                offset: offset_of!(Self, colour) as u32,
            },
            vk::VertexInputAttributeDescription {
                binding: 0,
                location: 2,
                format: vk::Format::R32G32_SFLOAT,
                offset: offset_of!(Self, texture_coord) as u32,
            },
        ]
    }
}

// im too lazy to abstract if it works it works

pub struct VertexBuffer {
    pub handle: vk::Buffer,
    pub buffer_memory: vk::DeviceMemory,
    pub vertex_length: u32,
    pub staging_buffer: Buffer,
    pub buffer_size: u64,
}

impl VertexBuffer {
    pub fn new(
        logical_device: &LogicalDevice,
        instance: &Instance,
        physical_device: &PhysicalDevice,
    ) -> Result<Self> {
        let buffer_size = std::mem::size_of_val(&VERTICES_DATA) as u64;
        //let staging_buffer = StageBuffer::new(&logical_device, &instance, &physical_device)?;
        let staging_buffer = shaders::Buffer::new(
            &logical_device,
            &instance,
            &*physical_device,
            vk::BufferUsageFlags::TRANSFER_SRC,
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            buffer_size,
        )?;
        unsafe {
            let data_ptr = logical_device.handle.map_memory(
                staging_buffer.buffer_memory,
                0,
                buffer_size,
                vk::MemoryMapFlags::empty(),
            )? as *mut Vertex;

            data_ptr.copy_from_nonoverlapping(VERTICES_DATA.as_ptr(), VERTICES_DATA.len());

            logical_device
                .handle
                .unmap_memory(staging_buffer.buffer_memory);
        };

        println!("Making VertexBuffer");
        let handle = unsafe {
            logical_device.handle.create_buffer(
                &vk::BufferCreateInfo::default()
                    .usage(vk::BufferUsageFlags::VERTEX_BUFFER | vk::BufferUsageFlags::TRANSFER_DST)
                    .size(buffer_size), // dont like that its just grabign the triangle
                None,
            )?
        };

        let memory_requirements =
            unsafe { logical_device.handle.get_buffer_memory_requirements(handle) };

        let required_memory_flags: vk::MemoryPropertyFlags =
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;

        let memory_type = Self::find_memory_type(
            memory_requirements.memory_type_bits,
            required_memory_flags,
            unsafe { instance.get_physical_device_memory_properties(physical_device.handle) },
        );

        let buffer_memory = unsafe {
            logical_device.handle.allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(memory_requirements.size)
                    .memory_type_index(memory_type),
                None,
            )?
        };
        unsafe {
            logical_device
                .handle
                .bind_buffer_memory(handle, buffer_memory, 0)?
        };
        Ok(Self {
            handle,
            buffer_memory,
            vertex_length: VERTICES_DATA.len() as u32,
            staging_buffer,
            buffer_size,
        })
    }

    fn find_memory_type(
        type_filter: u32,
        required_properties: vk::MemoryPropertyFlags,
        mem_properties: vk::PhysicalDeviceMemoryProperties,
    ) -> u32 {
        for (i, memory_type) in mem_properties.memory_types.iter().enumerate() {
            if (type_filter & (1 << i)) > 0
                && memory_type.property_flags.contains(required_properties)
            {
                return i as u32;
            }
        }

        panic!("Failed to find suitable memory type!")
    }

    pub fn clean_up(&mut self, logical_device: &LogicalDevice) {
        unsafe {
            self.staging_buffer.clean_up(&logical_device);
            logical_device.handle.destroy_buffer(self.handle, None);
            logical_device.handle.free_memory(self.buffer_memory, None);
            println!("Destroyed vertex buffers");
        };
    }
}

pub struct StageBuffer {
    pub handle: vk::Buffer,
    pub buffer_memory: vk::DeviceMemory,
}

impl StageBuffer {
    pub fn new(
        logical_device: &LogicalDevice,
        instance: &Instance,
        physical_device: &PhysicalDevice,
    ) -> Result<Self> {
        println!("Making StageBuffer");
        let handle = unsafe {
            logical_device.handle.create_buffer(
                &vk::BufferCreateInfo::default()
                    .usage(vk::BufferUsageFlags::TRANSFER_SRC)
                    .size(std::mem::size_of_val(&VERTICES_DATA) as u64), // dont like that its just grabign the triangle
                None,
            )?
        };

        let memory_requirements =
            unsafe { logical_device.handle.get_buffer_memory_requirements(handle) };

        let required_memory_flags: vk::MemoryPropertyFlags =
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;

        let memory_type = Self::find_memory_type(
            memory_requirements.memory_type_bits,
            required_memory_flags,
            unsafe { instance.get_physical_device_memory_properties(physical_device.handle) },
        );

        let buffer_memory = unsafe {
            logical_device.handle.allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(memory_requirements.size)
                    .memory_type_index(memory_type),
                None,
            )?
        };

        unsafe {
            logical_device
                .handle
                .bind_buffer_memory(handle, buffer_memory, 0)?
        };

        Ok(Self {
            handle,
            buffer_memory,
        })
    }

    fn find_memory_type(
        type_filter: u32,
        required_properties: vk::MemoryPropertyFlags,
        mem_properties: vk::PhysicalDeviceMemoryProperties,
    ) -> u32 {
        for (i, memory_type) in mem_properties.memory_types.iter().enumerate() {
            if (type_filter & (1 << i)) > 0
                && memory_type.property_flags.contains(required_properties)
            {
                return i as u32;
            }
        }

        panic!("Failed to find suitable memory type!")
    }

    pub fn clean_up(&mut self, logical_device: &LogicalDevice) {
        unsafe {
            logical_device.handle.destroy_buffer(self.handle, None);
            logical_device.handle.free_memory(self.buffer_memory, None);
            println!("Destroyed staging buffers");
        };
    }
}

pub struct IndexBuffer {
    pub handle: vk::Buffer,
    pub buffer_memory: vk::DeviceMemory,
    pub staging_buffer: StageBuffer,
    pub index_length: u32,
    pub buffer_size: u64,
}

impl IndexBuffer {
    pub fn new(
        logical_device: &LogicalDevice,
        instance: &Instance,
        physical_device: &PhysicalDevice,
    ) -> Result<Self> {
        let buffer_size = std::mem::size_of_val(&INDICES_DATA) as u64;
        let staging_buffer = StageBuffer::new(&logical_device, &instance, &physical_device)?;
        unsafe {
            let data_ptr = logical_device.handle.map_memory(
                staging_buffer.buffer_memory,
                0,
                buffer_size,
                vk::MemoryMapFlags::empty(),
            )? as *mut u32;

            data_ptr.copy_from_nonoverlapping(INDICES_DATA.as_ptr(), INDICES_DATA.len());

            logical_device
                .handle
                .unmap_memory(staging_buffer.buffer_memory);
        };

        println!("Making IndexBuffer");
        let handle = unsafe {
            logical_device.handle.create_buffer(
                &vk::BufferCreateInfo::default()
                    .usage(vk::BufferUsageFlags::INDEX_BUFFER | vk::BufferUsageFlags::TRANSFER_DST)
                    .size(buffer_size), // dont like that its just grabign the triangle
                None,
            )?
        };

        let memory_requirements =
            unsafe { logical_device.handle.get_buffer_memory_requirements(handle) };

        let required_memory_flags: vk::MemoryPropertyFlags =
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;

        let memory_type = Self::find_memory_type(
            memory_requirements.memory_type_bits,
            required_memory_flags,
            unsafe { instance.get_physical_device_memory_properties(physical_device.handle) },
        );

        let buffer_memory = unsafe {
            logical_device.handle.allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(memory_requirements.size)
                    .memory_type_index(memory_type),
                None,
            )?
        };
        unsafe {
            logical_device
                .handle
                .bind_buffer_memory(handle, buffer_memory, 0)?
        };

        Ok(Self {
            handle,
            buffer_memory,
            staging_buffer,
            index_length: INDICES_DATA.len() as u32,
            buffer_size,
        })
    }

    fn find_memory_type(
        type_filter: u32,
        required_properties: vk::MemoryPropertyFlags,
        mem_properties: vk::PhysicalDeviceMemoryProperties,
    ) -> u32 {
        for (i, memory_type) in mem_properties.memory_types.iter().enumerate() {
            if (type_filter & (1 << i)) > 0
                && memory_type.property_flags.contains(required_properties)
            {
                return i as u32;
            }
        }

        panic!("Failed to find suitable memory type!")
    }

    pub fn clean_up(&mut self, logical_device: &LogicalDevice) {
        unsafe {
            self.staging_buffer.clean_up(logical_device);
            logical_device.handle.destroy_buffer(self.handle, None);
            logical_device.handle.free_memory(self.buffer_memory, None);
            println!("Destroyed index buffers");
        };
    }
}

//#[derive(Clone, Debug, Copy)]
pub struct UniformBufferObject {
    pub model: Matrix4<f32>,
    pub view: Matrix4<f32>,
    pub proj: Matrix4<f32>,
}

pub struct Buffer {
    pub handle: vk::Buffer,
    pub buffer_memory: vk::DeviceMemory,
}

impl Buffer {
    pub fn new(
        logical_device: &LogicalDevice,
        instance: &Instance,
        physical_device: &PhysicalDevice,
        usage_flags: vk::BufferUsageFlags,
        required_memory_flags: vk::MemoryPropertyFlags,
        size: u64,
    ) -> Result<Self> {
        println!("Making Buffer of size {}", size);
        let handle = unsafe {
            logical_device.handle.create_buffer(
                &vk::BufferCreateInfo::default()
                    .usage(usage_flags)
                    .size(size),
                None,
            )?
        };

        let memory_requirements =
            unsafe { logical_device.handle.get_buffer_memory_requirements(handle) };

        let memory_type = Self::find_memory_type(
            memory_requirements.memory_type_bits,
            required_memory_flags,
            unsafe { instance.get_physical_device_memory_properties(physical_device.handle) },
        );

        let buffer_memory = unsafe {
            logical_device.handle.allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(memory_requirements.size)
                    .memory_type_index(memory_type),
                None,
            )?
        };

        unsafe {
            logical_device
                .handle
                .bind_buffer_memory(handle, buffer_memory, 0)?
        };

        Ok(Self {
            handle,
            buffer_memory,
        })
    }

    fn find_memory_type(
        type_filter: u32,
        required_properties: vk::MemoryPropertyFlags,
        mem_properties: vk::PhysicalDeviceMemoryProperties,
    ) -> u32 {
        for (i, memory_type) in mem_properties.memory_types.iter().enumerate() {
            if (type_filter & (1 << i)) > 0
                && memory_type.property_flags.contains(required_properties)
            {
                return i as u32;
            }
        }

        panic!("Failed to find suitable memory type!")
    }

    pub fn clean_up(&mut self, logical_device: &LogicalDevice) {
        unsafe {
            logical_device.handle.destroy_buffer(self.handle, None);
            logical_device.handle.free_memory(self.buffer_memory, None);
            println!("Destroyed buffer");
        };
    }
}

pub struct DescriptorSets {
    pub handle: Vec<vk::DescriptorSet>,
}

impl DescriptorSets {
    pub fn new(
        logical_device: &LogicalDevice,
        descriptor_pool: vk::DescriptorPool,
        descriptor_layout: vk::DescriptorSetLayout,
        image_count: usize,
        uniform_buffers: &Vec<Buffer>,
        image_texture_view: vk::ImageView,
        texture_sampler: vk::Sampler,
    ) -> Result<Self> {
        println!("Making DescriptorSets");
        let mut layouts: Vec<vk::DescriptorSetLayout> = vec![];
        for _ in 0..image_count {
            layouts.push(descriptor_layout);
        }

        let handle = unsafe {
            logical_device.handle.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(descriptor_pool)
                    .set_layouts(&layouts),
            )?
        };

        for (i, &descriptor_set) in handle.iter().enumerate() {
            unsafe {
                logical_device.handle.update_descriptor_sets(
                    &[
                        vk::WriteDescriptorSet::default()
                            .dst_set(descriptor_set)
                            .dst_binding(0)
                            .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                            .buffer_info(&[vk::DescriptorBufferInfo::default()
                                .buffer(uniform_buffers[i].handle)
                                .offset(0)
                                .range(std::mem::size_of::<UniformBufferObject>() as u64)]),
                        vk::WriteDescriptorSet::default()
                            .dst_binding(1)
                            .dst_set(descriptor_set)
                            .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                            .image_info(&[vk::DescriptorImageInfo::default()
                                .sampler(texture_sampler)
                                .image_view(image_texture_view)
                                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)]),
                    ],
                    &[],
                )
            };
        }

        Ok(Self { handle })
    }
}

pub struct TextureImage {
    image_texture: Image,
    image_texture_memory: DeviceMemory,
    path: String,
    width: u32,
    height: u32,
    buffer: shaders::Buffer,
    image_size: u64,
}

impl TextureImage {
    pub fn new(
        logical_device: &LogicalDevice,
        instance: &Instance,
        physical_device: &PhysicalDevice,
        path: &str,
        required_memory_properties: vk::MemoryPropertyFlags,
    ) -> Result<Self> {
        println!("Making TextureImage");
        let mut image = image::open(path)?;
        image = image.fliph();
        let width = image.width();
        let height = image.height();

        let image_size = (std::mem::size_of::<u8>() as u32 * width * height * 4) as vk::DeviceSize;

        let image_data = image.into_rgba8().into_raw();

        let staging_buffer = shaders::Buffer::new(
            &logical_device,
            &instance,
            &*physical_device,
            vk::BufferUsageFlags::TRANSFER_SRC,
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            image_size,
        )?;

        unsafe {
            let data_ptr = logical_device
                .handle
                .map_memory(
                    staging_buffer.buffer_memory,
                    0,
                    image_size,
                    vk::MemoryMapFlags::empty(),
                )
                .expect("Failed to Map Memory") as *mut u8;

            data_ptr.copy_from_nonoverlapping(image_data.as_ptr(), image_data.len());

            logical_device
                .handle
                .unmap_memory(staging_buffer.buffer_memory);
        }

        let image_texture = unsafe {
            logical_device.handle.create_image(
                &vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_2D)
                    .extent(vk::Extent3D {
                        width,
                        height,
                        depth: 1,
                    })
                    .mip_levels(1)
                    .array_layers(1)
                    .tiling(vk::ImageTiling::OPTIMAL)
                    .sharing_mode(vk::SharingMode::EXCLUSIVE)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .flags(vk::ImageCreateFlags::empty())
                    .usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST)
                    .initial_layout(vk::ImageLayout::UNDEFINED)
                    .format(vk::Format::R8G8B8A8_SRGB)
                    .queue_family_indices(&[logical_device.graphics_queue_idx]),
                None,
            )?
        };

        let image_memory_requirement = unsafe {
            logical_device
                .handle
                .get_image_memory_requirements(image_texture)
        };

        let image_texture_memory = unsafe {
            logical_device.handle.allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(image_memory_requirement.size)
                    .memory_type_index(Self::find_memory_type(
                        image_memory_requirement.memory_type_bits,
                        required_memory_properties,
                        instance.get_physical_device_memory_properties(physical_device.handle),
                    )),
                None,
            )?
        };

        unsafe {
            logical_device
                .handle
                .bind_image_memory(image_texture, image_texture_memory, 0)
                .expect("Failed to bind Image Memmory!");
        }

        Ok(Self {
            image_texture,
            image_texture_memory,
            path: path.to_string(),
            width,
            height,
            buffer: staging_buffer,
            image_size,
        })
    }

    pub fn copy_buffer_to_image(
        &self,
        logical_device: &LogicalDevice,
        image_subresource: vk::ImageSubresourceLayers,
        command_buffer: vk::CommandBuffer,
    ) {
        unsafe {
            logical_device.handle.cmd_copy_buffer_to_image(
                command_buffer,
                self.buffer.handle,
                self.image_texture,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                &[vk::BufferImageCopy::default()
                    .image_subresource(image_subresource)
                    .image_extent(
                        vk::Extent3D::default()
                            .width(self.width)
                            .height(self.height)
                            .depth(1),
                    )],
            )
        };
    }

    fn find_memory_type(
        type_filter: u32,
        required_properties: vk::MemoryPropertyFlags,
        mem_properties: vk::PhysicalDeviceMemoryProperties,
    ) -> u32 {
        for (i, memory_type) in mem_properties.memory_types.iter().enumerate() {
            if (type_filter & (1 << i)) > 0
                && memory_type.property_flags.contains(required_properties)
            {
                return i as u32;
            }
        }

        panic!("Failed to find suitable memory type!")
    }

    fn clean_up(&mut self, logical_device: &LogicalDevice) {
        unsafe {
            logical_device
                .handle
                .destroy_image(self.image_texture, None);
            self.buffer.clean_up(logical_device);
            logical_device
                .handle
                .free_memory(self.image_texture_memory, None);
        };
    }
}

//um idk if i should code it like this
pub struct TextureMapper {
    pub images: Vec<TextureImage>,
    pub sampler: vk::Sampler,
    pub image_views: Vec<vk::ImageView>, // no idea if i need one for each image
                                         // maybe make hashmap idk
}

impl TextureMapper {
    pub fn new(logical_device: &LogicalDevice) -> Result<Self> {
        println!("Making Texture Mapper");
        let sampler = unsafe {
            logical_device.handle.create_sampler(
                &vk::SamplerCreateInfo::default()
                    .mag_filter(vk::Filter::LINEAR)
                    .min_filter(vk::Filter::LINEAR)
                    .address_mode_u(vk::SamplerAddressMode::REPEAT)
                    .address_mode_v(vk::SamplerAddressMode::REPEAT)
                    .address_mode_w(vk::SamplerAddressMode::REPEAT)
                    .unnormalized_coordinates(false)
                    .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
                    .mip_lod_bias(0.0)
                    .min_lod(0.0)
                    .max_lod(0.0)
                    .compare_enable(false)
                    .compare_op(vk::CompareOp::ALWAYS),
                None,
            )?
        };

        Ok(Self {
            images: Vec::default(),
            sampler,
            image_views: Vec::default(),
        })
    }

    pub fn add_image(
        &mut self,
        instance: &ash::Instance,
        logical_device: &LogicalDevice,
        physical_device: &PhysicalDevice,
        command_pool: vk::CommandPool,
    ) -> Result<()> {
        let format = vk::Format::R8G8B8A8_SRGB;

        let subresource_range = vk::ImageSubresourceRange::default()
            .aspect_mask(vk::ImageAspectFlags::COLOR)
            .base_mip_level(0)
            .level_count(1)
            .base_array_layer(0)
            .layer_count(1);

        let image = TextureImage::new(
            logical_device,
            instance,
            physical_device,
            IMAGE_PATH,
            vk::MemoryPropertyFlags::DEVICE_LOCAL,
        )?;

        let command_buffer = RendererPipeline::single_command(logical_device, command_pool)?;

        unsafe {
            logical_device.handle.cmd_pipeline_barrier(
                command_buffer,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::default(),
                &[],
                &[],
                &[vk::ImageMemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::empty())
                    .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                    .old_layout(vk::ImageLayout::UNDEFINED)
                    .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .image(image.image_texture)
                    .subresource_range(subresource_range)],
            );
            RendererPipeline::end_single_command(logical_device, command_buffer)?;
            let command_buffer2 = RendererPipeline::single_command(logical_device, command_pool)?;

            image.copy_buffer_to_image(
                logical_device,
                vk::ImageSubresourceLayers::default()
                    .aspect_mask(vk::ImageAspectFlags::COLOR)
                    .mip_level(0)
                    .base_array_layer(0)
                    .layer_count(1),
                command_buffer2,
            );

            RendererPipeline::end_single_command(logical_device, command_buffer2)?;
            let command_buffer3 = RendererPipeline::single_command(logical_device, command_pool)?;

            logical_device.handle.cmd_pipeline_barrier(
                command_buffer3,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::FRAGMENT_SHADER,
                vk::DependencyFlags::default(),
                &[],
                &[],
                &[vk::ImageMemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                    .dst_access_mask(vk::AccessFlags::SHADER_READ)
                    .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                    .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .image(image.image_texture)
                    .subresource_range(subresource_range)],
            );
            RendererPipeline::end_single_command(logical_device, command_buffer3)?;
        };

        let texture_image_view = unsafe {
            logical_device.handle.create_image_view(
                &vk::ImageViewCreateInfo::default()
                    .view_type(vk::ImageViewType::TYPE_2D)
                    .format(format)
                    .image(image.image_texture)
                    .subresource_range(subresource_range),
                None,
            )?
        };

        self.images.push(image);
        self.image_views.push(texture_image_view);

        Ok(())
    }

    pub fn clean_up(&mut self, logical_device: &LogicalDevice) {
        for i in 0..self.images.iter().count() {
            unsafe {
                logical_device
                    .handle
                    .destroy_image_view(self.image_views[i], None)
            };
            self.images[i].clean_up(logical_device);
        }
        println!("Destroyed texture image views");
        unsafe {
            logical_device.handle.destroy_sampler(self.sampler, None);
        }
        println!("Destroyed sampler");
    }
}
