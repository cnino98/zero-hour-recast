//! Execute the real WGSL combiner, including the source's exceptional arg order.
use super::{Duration, MapMode, PollType, gpu_world};
use bevy::render::{
    render_resource::{
        BindGroupDescriptor, BindGroupEntry, BufferDescriptor, BufferUsages,
        CommandEncoderDescriptor, ComputePassDescriptor, PipelineCompilationOptions,
        RawComputePipelineDescriptor, ShaderModuleDescriptor, ShaderSource,
    },
    renderer::{RenderDevice, RenderQueue},
};

#[test]
#[ignore = "requires GPU device"]
fn actual_shader_detail_combiner_preserves_current_first_modalpha_and_subtraction_operands() {
    let world = gpu_world();
    let device = world.resource::<RenderDevice>();
    let queue = world.resource::<RenderQueue>();
    let source = include_str!("../../../source_material.wgsl");
    let (_, body) = source
        .split_once("fn combine_detail")
        .expect("production detail combiner");
    let source = format!(
        "fn combine_detail{body}\n\
        @group(0) @binding(0) var<storage,read_write> results:array<vec4<f32>,4>;\n\
        @compute @workgroup_size(1) fn main() {{\n\
            let current=vec4<f32>(0.1,0.2,0.3,0.25);\n\
            let detail=vec4<f32>(0.4,0.5,0.6,0.75);\n\
            results[0]=combine_detail(current,detail,12u,0u);\n\
            results[1]=combine_detail(current,detail,5u,1u);\n\
            results[2]=combine_detail(current,detail,6u,2u);\n\
            results[3]=combine_detail(current,detail,8u,3u);\n\
        }}"
    );
    let module = device.create_and_validate_shader_module(ShaderModuleDescriptor {
        label: Some("source radar-world detail combiner"),
        source: ShaderSource::Wgsl(source.into()),
    });
    let pipeline = device.create_compute_pipeline(&RawComputePipelineDescriptor {
        label: Some("original detail operand test"),
        layout: None,
        module: &module,
        entry_point: Some("main"),
        compilation_options: PipelineCompilationOptions::default(),
        cache: None,
    });
    let output = device.create_buffer(&BufferDescriptor {
        label: Some("detail results"),
        size: 64,
        usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let readback = device.create_buffer(&BufferDescriptor {
        label: Some("detail readback"),
        size: 64,
        usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bind_group = device
        .wgpu_device()
        .create_bind_group(&BindGroupDescriptor {
            label: Some("detail storage"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[BindGroupEntry {
                binding: 0,
                resource: output.as_entire_binding(),
            }],
        });
    let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bind_group, &[]);
        pass.dispatch_workgroups(1, 1, 1);
    }
    encoder.copy_buffer_to_buffer(&output, 0, &readback, 0, 64);
    queue.submit([encoder.finish()]);
    let (sent, received) = std::sync::mpsc::channel();
    readback
        .slice(..)
        .map_async(MapMode::Read, move |result| sent.send(result).unwrap());
    device
        .poll(PollType::Wait {
            submission_index: None,
            timeout: Some(Duration::from_secs(10)),
        })
        .unwrap();
    received
        .recv_timeout(Duration::from_secs(1))
        .unwrap()
        .unwrap();
    let mapped = readback.slice(..).get_mapped_range();
    let actual: Vec<_> = mapped
        .chunks_exact(4)
        .map(|value| f32::from_le_bytes(value.try_into().unwrap()))
        .collect();
    // Source ShaderClass binds CURRENT as arg1 specifically for MODALPHAADDCOLOR;
    // SUB/SUBR deliberately retain their opposite implemented operands.
    let expected = [
        0.2, 0.325, 0.45, 0.25, 0.3, 0.3, 0.3, 0.75, 0.0, 0.0, 0.0, 0.1875, 0.175, 0.275, 0.375,
        0.8125,
    ];
    for (actual, expected) in actual.into_iter().zip(expected) {
        assert!(
            (actual - expected).abs() < 0.000_001,
            "{actual} != {expected}"
        );
    }
    drop(mapped);
    readback.unmap();
}
