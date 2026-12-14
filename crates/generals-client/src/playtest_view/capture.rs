//! Render readiness and asynchronous screenshot capture systems.
use super::{
    AppExit, Arc, CameraRig, Capture, CaptureStage, CaptureSurface, ExtractSchedule,
    ExtractedWindows, MainWorld, Mutex, PathBuf, PipelineCache, Render, RenderApp, RenderSystems,
    Screenshot, ScreenshotCaptured, SurfaceFrame, pipeline_error,
};
use bevy::prelude::*;
use bevy::render::{
    render_resource::SpecializedRenderPipelines, view::screenshot::ScreenshotToScreenPipeline,
};

pub fn register_capture(app: &mut App, enabled: bool, output: PathBuf) {
    app.insert_resource(Capture {
        stage: if enabled {
            CaptureStage::Rendering
        } else {
            CaptureStage::Disabled
        },
        frames: 0,
        output,
        intermediate: None,
        pipelines_ready: false,
        pipeline_error: None,
        started_at: None,
    });
    let surface = CaptureSurface(Arc::new(Mutex::new(SurfaceFrame {
        saved: false,
        available: false,
        copy_format: None,
        requested: false,
        captured: None,
        pipeline_error: None,
    })));
    app.insert_resource(surface.clone());
    if enabled {
        app.sub_app_mut(RenderApp).add_systems(
            Render,
            prepare_window_copy
                .after(RenderSystems::PrepareViews)
                .before(RenderSystems::Render),
        );
    }
    if enabled
        || app
            .world()
            .contains_resource::<crate::render::render_performance::Timings>()
    {
        app.add_systems(Update, capture_window_events);
        app.sub_app_mut(RenderApp)
            .insert_resource(surface)
            .add_systems(ExtractSchedule, capture_readiness)
            .add_systems(
                Render,
                (
                    capture_surface
                        .after(RenderSystems::PrepareViews)
                        .before(RenderSystems::Render),
                    capture_pipeline_result
                        .after(RenderSystems::Render)
                        .before(RenderSystems::Cleanup),
                ),
            );
    }
}

// Bevy redirects screenshot frames into an offscreen texture. Until the
// matching copy pipeline is compiled, the PNG can be valid but the window
// can still present an unwritten drawable. Queue the same specialization
// before the first request and let the normal render schedule compile it.
fn prepare_window_copy(
    windows: Res<ExtractedWindows>,
    pipeline: Res<ScreenshotToScreenPipeline>,
    mut copies: ResMut<SpecializedRenderPipelines<ScreenshotToScreenPipeline>>,
    cache: Res<PipelineCache>,
    surface: Res<CaptureSurface>,
) {
    let windows = windows.into_inner();
    let (cache, pipeline) = (cache.into_inner(), pipeline.into_inner());
    let ready_format = windows
        .primary
        .and_then(|entity| windows.get(&entity))
        .and_then(|window| window.swap_chain_texture_view_format)
        .filter(|&format| {
            let id = copies.specialize(cache, pipeline, format);
            cache.get_render_pipeline(id).is_some()
        });
    surface
        .into_inner()
        .0
        .lock()
        .expect("capture surface lock")
        .copy_format = ready_format;
}

fn capture_window_events(
    mut occlusion: MessageReader<bevy::window::WindowOccluded>,
    mut focus: MessageReader<bevy::window::WindowFocused>,
) {
    for event in occlusion.read() {
        eprintln!(
            "Diagnostic window {:?}: occluded={}",
            event.window, event.occluded
        );
    }
    for event in focus.read() {
        eprintln!(
            "Diagnostic window {:?}: focused={}",
            event.window, event.focused
        );
    }
}

fn capture_surface(
    windows: Res<ExtractedWindows>,
    cameras: Res<bevy::render::camera::SortedCameras>,
    surface: Res<CaptureSurface>,
) {
    let windows = windows.into_inner();
    let cameras = cameras.into_inner();
    let surface = surface.into_inner();
    let available = windows
        .primary
        .and_then(|entity| windows.get(&entity))
        .is_some_and(|window| window.swap_chain_texture_view.is_some());
    let mut frame = surface.0.lock().expect("capture surface lock");
    if frame.available != available {
        eprintln!(
            "Diagnostic drawable available={available} primary={:?} windows={} cameras={}",
            windows.primary,
            windows.len(),
            cameras.0.len()
        );
    }
    frame.available = available;
    if frame.requested {
        frame.captured = Some(available);
    }
}

fn capture_pipeline_result(pipelines: Res<PipelineCache>, surface: Res<CaptureSurface>) {
    let pipelines = pipelines.into_inner();
    let surface = surface.into_inner();
    let mut frame = surface.0.lock().expect("capture surface lock");
    if frame.requested {
        frame.pipeline_error = pipelines
            .pipelines()
            .find_map(|pipeline| pipeline_error(&pipeline.state));
        frame.captured = frame.captured.map(|available| {
            available
                && frame.copy_format.is_some()
                && pipelines.waiting_pipelines().next().is_none()
                && frame.pipeline_error.is_none()
        });
        frame.requested = false;
    }
}

fn capture_readiness(
    mut main_world: ResMut<MainWorld>,
    pipelines: Res<PipelineCache>,
    surface: Res<CaptureSurface>,
) {
    let pipelines = pipelines.into_inner();
    let surface = surface.into_inner();
    // Follow Bevy's loading_screen example: pipeline compilation belongs to the
    // render world, while screenshot requests are issued by the main world.
    if let Some(mut capture) = main_world.get_resource_mut::<Capture>() {
        capture.inspect_pipelines(
            pipelines.waiting_pipelines().next().is_some(),
            pipelines.pipelines().map(|pipeline| &pipeline.state),
        );
        let mut frame = surface.0.lock().expect("capture surface lock");
        if matches!(capture.stage, CaptureStage::Pending) && frame.captured.is_none() {
            frame.requested = true;
        }
    }
}

pub fn capture(
    mut commands: Commands,
    mut capture: ResMut<Capture>,
    rig: Option<Res<CameraRig>>,
    shell: Option<Res<crate::playtest::startup::Shell>>,
    surface: Res<CaptureSurface>,
    time: Res<Time<Real>>,
    mut exit: MessageWriter<AppExit>,
) {
    let shell = shell.map(Res::into_inner);
    let surface = surface.into_inner();
    let time = time.into_inner();

    if !matches!(capture.stage, CaptureStage::Disabled)
        && let Some(error) = capture.pipeline_error.take()
    {
        capture.stage = CaptureStage::Disabled;
        eprintln!("Smoke capture rejected a failed render pipeline: {error}");
        exit.write(AppExit::error());
        return;
    }

    if matches!(
        capture.stage,
        CaptureStage::Disabled | CaptureStage::Waiting
    ) || rig.is_some_and(|rig| rig.generation == u32::MAX)
    {
        return;
    }
    let started_at = *capture
        .started_at
        .get_or_insert_with(|| time.elapsed_secs());
    if time.elapsed_secs() - started_at >= 60.0 {
        let pending = matches!(capture.stage, CaptureStage::Pending);
        capture.stage = CaptureStage::Disabled;
        let (available, copy_format) = {
            let frame = surface.0.lock().expect("capture surface lock");
            (frame.available, frame.copy_format)
        };
        eprintln!(
            "Smoke capture timed out: stable frames={}, pipelines ready={}, drawable available={available}, copy format={copy_format:?}, pending={pending}",
            capture.frames, capture.pipelines_ready
        );
        exit.write(AppExit::error());
        return;
    }
    if matches!(capture.stage, CaptureStage::Pending) {
        return;
    }
    let mut frame = surface.0.lock().expect("capture surface lock");
    if matches!(capture.stage, CaptureStage::Rendering)
        && capture.frames == 0
        && capture.pipelines_ready
        && frame.can_capture()
    {
        eprintln!(
            "Smoke render became ready after {:.2} seconds; waiting for stable frames",
            time.elapsed_secs() - started_at
        );
        if let Some(shell) = &shell {
            eprintln!(
                "Startup shell render ready: elapsed_ms={:.3}",
                shell.startup_elapsed_ms()
            );
        }
    }
    if !capture.request_ready(&mut frame) {
        return;
    }
    drop(frame);
    commands
        .spawn(Screenshot::primary_window())
        .observe(finish_capture);
}

fn finish_capture(
    mut event: On<ScreenshotCaptured>,
    mut capture: ResMut<Capture>,
    surface: Res<CaptureSurface>,
    mut exit: MessageWriter<AppExit>,
    timings: Option<Res<crate::render::render_performance::Timings>>,
) {
    let profiling = timings.map(Res::into_inner).is_some();
    let surface = surface.into_inner();
    if !matches!(capture.stage, CaptureStage::Pending) {
        return;
    }
    let accepted = capture.complete_frame(&mut surface.0.lock().expect("capture surface lock"));
    if accepted {
        let output = capture.intermediate.map_or_else(
            || capture.output.clone(),
            |filename| capture.output.with_file_name(filename),
        );
        let result = std::mem::take(&mut event.image)
            .try_into_dynamic()
            .map_err(|error| error.to_string())
            .and_then(|image| {
                image
                    .to_rgb8()
                    .save(&output)
                    .map_err(|error| error.to_string())
            });
        match result {
            Ok(()) => {
                let final_image = capture.intermediate.take().is_none();
                capture.started_at = None;
                surface.0.lock().expect("capture surface lock").saved = final_image;
                eprintln!("Verified screenshot saved: {}", output.display());
                if final_image && !profiling {
                    exit.write(AppExit::Success);
                }
            }
            Err(error) => {
                eprintln!("Unable to save verified screenshot: {error}");
                exit.write(AppExit::error());
            }
        }
    } else {
        // Bevy can emit an untouched zero buffer when macOS supplies no drawable.
        // Reject that frame using its surface status, without inspecting pixels.
        // Bevy marks the completed request Captured and removes it next First.
        // Request another real frame within the existing deadline; never save
        // this readback or reuse another frame's drawable result.
        eprintln!(
            "Smoke capture discarded: requested frame lacked a drawable or ready shaders; retrying."
        );
    }
}
