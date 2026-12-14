use crate::content::world_data::RENDER_TO_SOURCE;
use crate::playtest_view;
use bevy::{audio::Volume, ecs::system::SystemParam, prelude::*};

use super::{
    Match, Mouse, Request, Sequence, SourceAudio,
    data::{Event, INTERRUPT},
};

#[derive(Component)]
pub(super) struct Playing {
    pub(super) event: String,
    handle: Option<std::sync::Arc<()>>,
    #[cfg(local_validation)]
    pub(super) sample_names: Vec<String>,
    pub(super) object: Option<usize>,
    projectile: Option<u64>,
    orbital: Option<usize>,
    position: Option<Vec3>,
    volume: f32,
    volume_shift: f32,
    serial: u64,
    pitch: f32,
    looping: Option<super::looping::Template>,
    balance: Option<std::sync::Arc<std::sync::atomic::AtomicU32>>,
}

#[cfg(local_validation)]
#[derive(SystemParam)]
pub struct EventInspection<'w, 's> {
    sinks: Query<'w, 's, (&'static Playing, &'static AudioSink)>,
}

#[cfg(local_validation)]
impl EventInspection<'_, '_> {
    pub fn played(self, events: [(&str, Option<usize>, &[&str]); 3]) -> [bool; 3] {
        use bevy::audio::AudioSinkPlayback;
        let mut played = [false; 3];
        for (playing, sink) in self.sinks {
            if sink.position().as_secs_f64() <= 0.01 || playing.sample_names.is_empty() {
                continue;
            }
            for (index, (event, object, samples)) in events.iter().enumerate() {
                played[index] |= playing.event == *event
                    && playing.object == *object
                    && playing
                        .sample_names
                        .iter()
                        .all(|sample| samples.contains(&sample.as_str()));
            }
        }
        played
    }
}

#[derive(Default)]
struct Started {
    sounds: Vec<Active>,
    // doesViolateLimit counts admitted requests before processRequestList starts.
    // Keep that history even when a later request evicts an earlier sample.
    requests: Vec<String>,
}

struct Active {
    entity: Entity,
    event: String,
    object: Option<usize>,
    positional: bool,
    voice: bool,
    priority: u8,
    serial: u64,
}

impl Playing {
    fn continuation(&mut self, #[cfg(local_validation)] event: &Event) -> Option<Request> {
        let looping = self.looping.as_mut()?;
        let delay_ms = looping.take_continuation()?;
        Some(Request {
            uninterruptible: false,
            handle: self.handle.clone(),
            event: self.event.clone(),
            object: self.object,
            projectile: self.projectile,
            orbital: self.orbital,
            position: self.position,
            samples: Vec::new(),
            #[cfg(local_validation)]
            sample_names: vec![event.sounds[looping.previous].clone()],
            looping: self.looping.take(),
            pitch: self.pitch,
            volume: self.volume,
            volume_shift: self.volume_shift,
            delay_ms,
        })
    }

    fn update_spatial(&mut self, battle: Option<&Match>, listener: Vec3, right: Vec3) {
        if let Some(battle) = battle {
            self.follow(&battle.simulation);
        }
        if let (Some(balance), Some(position)) = (&self.balance, self.position) {
            balance.store(
                super::spatial::balance(listener, right, position).to_bits(),
                std::sync::atomic::Ordering::Relaxed,
            );
        }
    }

    fn follow(&mut self, game: &generals_sim::skirmish::Skirmish) {
        if let Some(id) = self.projectile {
            if let Some((position, _)) = game
                .projectiles
                .iter()
                .find(|projectile| projectile.id == id)
                .and_then(|projectile| projectile.effect_transform(&game.entities))
            {
                self.position = Some(Vec3::new(position[0], position[2], -position[1]));
            } else if let Some(looping) = &self.looping {
                looping
                    .stop
                    .store(true, std::sync::atomic::Ordering::Release);
            }
        } else if let (Some(id), Some(ordinal)) = (self.object, self.orbital) {
            if game
                .entities
                .get(id)
                .is_some_and(generals_sim::skirmish::Entity::exists)
                && let Some(target) = game
                    .particle_uplink_visuals(id)
                    .nth(ordinal)
                    .and_then(|visual| visual.target)
            {
                let [x, y, z] = target.position;
                self.position = Some(Vec3::new(
                    x,
                    z + generals_sim::skirmish::particle_uplink::ORBITAL_BEAM_AUDIO_Z_OFFSET,
                    -y,
                ));
            }
            // The source stop event retains the last drawable position for decay.
        } else if self.position.is_some()
            && let Some(id) = self.object
        {
            if game
                .entities
                .get(id)
                .is_some_and(generals_sim::skirmish::Entity::exists)
            {
                self.position = Some(playtest_view::unit_position(game, id) * RENDER_TO_SOURCE);
            } else if let Some(looping) = &self.looping {
                // AudioEventRTS retains the last position and marks its missing
                // owner dead; Miles then requests stop at the next completion.
                looping
                    .stop
                    .store(true, std::sync::atomic::Ordering::Release);
            }
        }
    }
}

type Sounds<'w, 's> = Query<'w, 's, (Entity, &'static mut Playing, Option<&'static mut AudioSink>)>;

#[derive(SystemParam)]
pub(super) struct Output<'w, 's> {
    commands: Commands<'w, 's>,
    assets: ResMut<'w, Assets<Sequence>>,
    playing: Sounds<'w, 's>,
    settings: Query<'w, 's, &'static mut PlaybackSettings>,
    timings: Option<Res<'w, crate::render::render_performance::Timings>>,
}

pub(super) fn reset_before_logic(
    mut commands: Commands,
    mut audio: ResMut<SourceAudio>,
    battle: Option<Res<Match>>,
    mut playing: Sounds,
) {
    let Some(battle) = battle else {
        return;
    };
    // Script startup and object updates enqueue this generation's sounds during
    // FixedUpdate. Retire the old match before accepting those events.
    reset_generation(&mut audio, battle.generation, &mut commands, &mut playing);
}

pub(super) fn update(
    output: Output,
    mut audio: ResMut<SourceAudio>,
    mouse: Option<ResMut<Mouse>>,
    battle: Option<Res<Match>>,
    mut animations: Option<ResMut<crate::model_animation::Animations>>,
) {
    let Output {
        mut commands,
        mut assets,
        mut playing,
        mut settings,
        timings,
    } = output;
    let _span = timings.as_deref().map(|timings| timings.span("audio"));
    let battle = battle.map(Res::into_inner);
    let mouse = battle.map(|_| mouse.expect("a loaded match requires mouse input for audio"));
    let audio = audio.as_mut();
    let reset = battle.is_some_and(|battle| {
        reset_generation(audio, battle.generation, &mut commands, &mut playing)
    });
    if let Some(battle) = battle {
        update_match_sounds(audio, battle, &playing, animations.as_deref_mut());
    }
    if let Some(mut mouse) = mouse {
        play_input_sounds(audio, &mut mouse);
    }
    if let Some(battle) = battle {
        stop_deleted_owners(&audio.requests, &battle.simulation);
    }
    let mut active = Vec::new();
    let mut continuations = Vec::new();
    let mut streams = Vec::new();
    let volume_changes = std::mem::take(&mut audio.volume_changes);
    for (entity, mut sound, sink) in &mut playing {
        if reset {
            continue;
        }
        sound.update_spatial(battle, audio.listener, audio.listener_right);
        let Some(volume) = playing_volume(audio, &mut sound, &volume_changes) else {
            if let Some(sink) = sink {
                sink.stop();
            }
            if let Some(looping) = &sound.looping {
                looping
                    .stop
                    .store(true, std::sync::atomic::Ordering::Release);
            }
            commands.entity(entity).despawn();
            continue;
        };
        if let Ok(mut settings) = settings.get_mut(entity) {
            settings.volume = volume;
        }
        if let Some(mut sink) = sink {
            if sink.empty() {
                #[cfg(local_validation)]
                let event = &audio.events[&sound.event];
                if let Some(request) = sound.continuation(
                    #[cfg(local_validation)]
                    event,
                ) {
                    continuations.push(request);
                }
                if audio.events[&sound.event].speech {
                    // Native completion clears the flag for any speech stream,
                    // including an overlapping request admitted in the same update.
                    audio.speech_disallowed = false;
                }
                commands.entity(entity).despawn();
                continue;
            }
            sink.set_volume(volume);
        }
        let event = &audio.events[&sound.event];
        if event.speech {
            streams.push(entity);
            continue;
        }
        active.push(Active {
            entity,
            event: sound.event.clone(),
            object: sound.object,
            positional: sound.position.is_some(),
            voice: event.voice,
            priority: event.priority,
            serial: sound.serial,
        });
    }
    audio.requests.retain(|request| {
        !audio.map_ambient.stopped(request.handle.as_ref())
            && !audio.aircraft.stopped(request.handle.as_ref())
            && !audio.move_sounds.stopped(request.handle.as_ref())
    });
    audio.map_ambient.finish_stops();
    audio.aircraft.finish_stops();
    audio.move_sounds.finish_stops();
    play_requests(
        &mut commands,
        &mut assets,
        audio,
        &mut playing,
        active,
        streams,
    );
    // Miles processes requests before the playing list. A completion observed
    // this update cannot spend its first delay quantum until the next update.
    audio.requests.extend(continuations);
}

fn play_input_sounds(audio: &mut SourceAudio, mouse: &mut Mouse) {
    if std::mem::take(&mut mouse.insufficient_funds) {
        audio.insufficient_funds();
    }
    for request in mouse.voices.drain(..) {
        audio.voice(&request);
    }
}

fn update_match_sounds(
    audio: &mut SourceAudio,
    battle: &Match,
    playing: &Sounds,
    animations: Option<&mut crate::model_animation::Animations>,
) {
    audio.update_capture(battle);
    audio.update_radar(battle);
    let eva_playing = playing.iter().any(|(_, playing, sink)| {
        use bevy::audio::AudioSinkPlayback;
        audio.sabotage.eva_name(&playing.event) && sink.is_none_or(|sink| !sink.empty())
    });
    let mut animations = animations;
    audio.update_sabotage(battle, eva_playing, &mut |bounds| {
        animations
            .as_deref_mut()
            .expect("active EVA requires the client random stream")
            .effect_integer(battle.generation, bounds)
    });
    if battle.started {
        audio.update_map_ambient(&battle.simulation, battle.viewed_player());
        audio.update_aircraft(&battle.simulation, battle.viewed_player());
        audio.update_hazards(&battle.simulation, battle.viewed_player());
        audio.update_fires(&battle.simulation, battle.viewed_player());
    }
}

// MilesAudioManager::processPlayingList tests every positional sample against
// the effective-volume threshold, including weapons and finite effects.
fn playing_volume(
    audio: &SourceAudio,
    sound: &mut Playing,
    changes: &[(String, f32)],
) -> Option<Volume> {
    if audio.map_ambient.stopped(sound.handle.as_ref())
        || audio.aircraft.stopped(sound.handle.as_ref())
        || audio.move_sounds.stopped(sound.handle.as_ref())
    {
        return None;
    }
    for (name, volume) in changes {
        if name == &sound.event {
            sound.volume = *volume * sound.volume_shift;
        }
    }
    let event = &audio.events[&sound.event];
    let volume = audio.volume(event, sound.volume, sound.position);
    let volume_divisor = if audio.settings.world_volume > 0.0 {
        audio.settings.sound_volume
    } else {
        1.0
    };
    if sound.position.is_some()
        && event.world
        && event.priority != 4
        && event.restrictions & super::data::ST_GLOBAL == 0
        && volume / volume_divisor < audio.settings.minimum_volume
    {
        None
    } else {
        Some(Volume::Linear(volume))
    }
}

fn stop_deleted_owners(requests: &[Request], game: &generals_sim::skirmish::Skirmish) {
    for request in requests {
        if request.position.is_some()
            && (request.object.is_some_and(|id| {
                !game
                    .entities
                    .get(id)
                    .is_some_and(generals_sim::skirmish::Entity::exists)
            }) || request.projectile.is_some_and(|id| {
                !game
                    .projectiles
                    .iter()
                    .any(|projectile| projectile.id == id)
            }))
            && let Some(looping) = &request.looping
        {
            looping
                .stop
                .store(true, std::sync::atomic::Ordering::Release);
        }
    }
}

fn play_requests(
    commands: &mut Commands,
    assets: &mut Assets<Sequence>,
    audio: &mut SourceAudio,
    playing: &mut Sounds,
    mut active: Vec<Active>,
    mut streams: Vec<Entity>,
) {
    let mut requests = std::mem::take(&mut audio.requests);
    // GameSounds admits immediate streams before Miles starts queued effects.
    // A stream can use lower-priority sample capacity without evicting that sample.
    requests.retain(|request| {
        let event = &audio.events[&request.event];
        !event.speech || speech_can_play(event, &active, audio.settings.sample_counts)
    });
    let mut started = Started::default();
    for mut request in requests {
        if !request_ready(&mut request) {
            audio.requests.push(request);
            continue;
        }
        if request
            .looping
            .as_ref()
            .is_some_and(|source| !source.can_start())
        {
            // A deferred loop opens its selected body as a new play request.
            // If that file is absent, playAudioEvent retires it without decay.
            continue;
        }
        let event = &audio.events[&request.event];
        let position = if event.world { request.position } else { None };
        let volume = audio.volume(event, request.volume, position);
        if event.priority != 4
            && event.restrictions & super::data::ST_GLOBAL == 0
            && position
                .is_some_and(|point| audio.listener.distance(point) >= audio.ranges(event)[1])
        {
            continue;
        }
        let admitted = if event.speech {
            Admission::Play
        } else {
            admission(
                event,
                &request,
                &active,
                &started,
                audio.settings.sample_counts,
            )
        };
        match admitted {
            Admission::Reject => continue,
            Admission::Play => {}
            Admission::Replace(kill) => {
                if let Ok((_, _, Some(sink))) = playing.get_mut(kill) {
                    sink.stop();
                }
                commands.entity(kill).despawn();
                active.retain(|sound| sound.entity != kill);
                started.sounds.retain(|sound| sound.entity != kill);
            }
        }
        let speech = event.speech;
        if speech && request.uninterruptible {
            for entity in std::mem::take(&mut streams) {
                if let Ok((_, _, Some(sink))) = playing.get_mut(entity) {
                    sink.stop();
                }
                commands.entity(entity).despawn();
            }
            audio.speech_disallowed = true;
        }
        let metadata = (!speech).then(|| {
            (
                request.event.clone(),
                request.object,
                event.voice,
                event.priority,
            )
        });
        let entity = spawn(commands, assets, audio, request, position, volume);
        if let Some((event, object, voice, priority)) = metadata {
            started.requests.push(event.clone());
            // Miles appends each successful sample immediately. Later requests
            // can reclaim this channel even before Bevy attaches its AudioSink.
            started.sounds.push(Active {
                entity,
                event,
                object,
                positional: position.is_some(),
                voice,
                priority,
                serial: audio.serial,
            });
        } else {
            streams.push(entity);
        }
    }
}

fn request_ready(request: &mut Request) -> bool {
    // shouldProcessRequestThisFrame/adjustRequest apply the same fixed quantum
    // to every sound, independently of render delta or whether it loops.
    if request.delay_ms < super::looping::FRAME_MS {
        true
    } else {
        request.delay_ms -= super::looping::FRAME_MS;
        false
    }
}

fn speech_can_play(event: &Event, active: &[Active], capacity: [usize; 2]) -> bool {
    // Represented script speech is nonpositional, without voice or limit controls.
    active.iter().filter(|sound| !sound.positional).count() < capacity[0]
        || active
            .iter()
            .any(|sound| !sound.positional && sound.priority < event.priority)
}

pub(super) fn retire_failed_audio(
    mut commands: Commands,
    mut audio: ResMut<SourceAudio>,
    playing: Query<(Entity, &Playing), Without<AudioSink>>,
) {
    // Last runs after Bevy has attempted to attach sinks in PostUpdate. These
    // sources are already decoded/in Assets, so no sink means opening failed.
    // Native protection and firing handles survive only successful output.
    for (entity, sound) in &playing {
        if audio.events[&sound.event].speech || sound.handle.is_some() {
            commands.entity(entity).despawn();
            if audio.events[&sound.event].speech {
                audio.speech_disallowed = false;
            }
        }
    }
}

enum Admission {
    Reject,
    Play,
    Replace(Entity),
}

// GameSounds::canPlayNow and MilesAudioManager::doesViolateLimit.
fn admission(
    event: &Event,
    request: &Request,
    active: &[Active],
    pending: &Started,
    capacity: [usize; 2],
) -> Admission {
    let positional = event.world && request.position.is_some();
    // isObjectPlayingVoice checks active sounds only. Immediate native requests
    // have requiresCheckForSample=false, so pending voices do not exclude each other.
    if event.voice
        && active.iter().any(|playing| {
            playing.voice && playing.object == request.object && request.object.is_some()
        })
        && event.control & INTERRUPT == 0
    {
        return Admission::Reject;
    }
    let same = active
        .iter()
        .filter(|playing| playing.event == request.event);
    let queued = pending
        .requests
        .iter()
        .filter(|name| **name == request.event)
        .count();
    if event.limit != 0 && same.clone().count() + queued >= event.limit {
        if event.control & INTERRUPT == 0 || queued >= event.limit {
            return Admission::Reject;
        }
        return same
            .min_by_key(|playing| playing.serial)
            .map_or(Admission::Reject, |playing| {
                Admission::Replace(playing.entity)
            });
    }
    let count = active
        .iter()
        .filter(|playing| playing.positional == positional)
        .count()
        + pending
            .sounds
            .iter()
            .filter(|sound| sound.positional == positional)
            .count();
    if count < capacity[usize::from(positional)] {
        return Admission::Play;
    }
    active
        .iter()
        .chain(&pending.sounds)
        .filter(|playing| playing.positional == positional && playing.priority < event.priority)
        .min_by_key(|playing| (playing.priority, playing.serial))
        .map_or(Admission::Reject, |playing| {
            Admission::Replace(playing.entity)
        })
}

fn spawn(
    commands: &mut Commands,
    assets: &mut Assets<Sequence>,
    audio: &mut SourceAudio,
    request: Request,
    position: Option<Vec3>,
    volume: f32,
) -> Entity {
    let balance = position.map(|position| {
        std::sync::Arc::new(std::sync::atomic::AtomicU32::new(
            super::spatial::balance(audio.listener, audio.listener_right, position).to_bits(),
        ))
    });
    let handle = assets.add(Sequence {
        samples: request.samples,
        looping: request.looping.clone(),
        balance: balance.clone(),
    });
    // A rerequest retains event identity, but Miles appends its new playback
    // to the end of the playing list used for oldest-playing interruption.
    audio.serial = audio.serial.wrapping_add(1);
    commands
        .spawn((
            AudioPlayer(handle),
            PlaybackSettings::ONCE
                .with_volume(Volume::Linear(volume))
                .with_speed(request.pitch),
            Playing {
                handle: request.handle,
                event: request.event,
                #[cfg(local_validation)]
                sample_names: request.sample_names,
                object: request.object,
                projectile: request.projectile,
                orbital: request.orbital,
                position,
                volume: request.volume,
                volume_shift: request.volume_shift,
                serial: audio.serial,
                pitch: request.pitch,
                looping: request.looping,
                balance,
            },
        ))
        .id()
}

fn reset_generation(
    audio: &mut SourceAudio,
    generation: u32,
    commands: &mut Commands,
    playing: &mut Sounds,
) -> bool {
    let reset = audio.generation != generation;
    if reset {
        for (entity, _, sink) in playing.iter_mut() {
            if let Some(sink) = sink {
                sink.stop();
            }
            commands.entity(entity).despawn();
        }
        audio.requests.clear();
        audio.reset_volumes();
        audio.volume_changes.clear();
        for event in audio.events.values_mut() {
            event.volume_override = None;
        }
        audio.aircraft.reset();
        audio.map_ambient.reset();
        audio.object_sounds.reset();
        audio.move_sounds.reset();
        audio.firing.reset();
        audio.wheels.reset();
        audio.hazards.reset();
        audio.fires.reset();
        audio.capture.reset();
        audio.radar.reset();
        audio.sabotage.reset();
        audio.speech_disallowed = false;
        audio.generation = generation;
    }
    reset
}

#[cfg(test)]
mod tests {
    use super::{Active, Admission, admission};
    use crate::source_audio::{Request, data};
    use bevy::prelude::{Entity, World};

    fn positional_sound() -> super::Playing {
        super::Playing {
            handle: None,
            event: "click".into(),
            #[cfg(local_validation)]
            sample_names: Vec::new(),
            object: Some(7),
            projectile: None,
            orbital: None,
            position: Some(bevy::prelude::Vec3::new(100.0, 0.0, 0.0)),
            volume: 1.0,
            volume_shift: 1.0,
            serial: 1,
            pitch: 1.0,
            looping: None,
            balance: None,
        }
    }

    #[test]
    fn movement_stream_stop_retires_only_its_pending_and_playing_identity() {
        use generals_sim::skirmish::sound_callbacks::{Event, Kind};
        let mut audio = super::super::lifecycle::tests::audio();
        audio.units[0].movement[0].clear();
        audio.units[0].movement[1] = "first".into();
        let callback = Event {
            object: 7,
            owner: 0,
            type_index: 0,
            position: [0.0; 3],
            clear_cells: 1,
            kind: Kind::MoveStart {
                really_damaged: false,
            },
        };
        audio.sound_callback(&callback, 0, true);
        let handle = audio.requests[0].handle.clone().unwrap();
        let mut owned = positional_sound();
        owned.event = "first".into();
        owned.position = None;
        owned.handle = Some(handle);
        let mut unrelated = positional_sound();
        unrelated.event = "first".into();
        unrelated.position = None;
        assert!(super::playing_volume(&audio, &mut owned, &[]).is_some());
        audio.sound_callback(
            &Event {
                kind: Kind::MoveStop,
                ..callback
            },
            0,
            true,
        );
        assert!(super::playing_volume(&audio, &mut owned, &[]).is_none());
        assert!(super::playing_volume(&audio, &mut unrelated, &[]).is_some());
        assert!(audio.move_sounds.stopped(audio.requests[0].handle.as_ref()));
    }

    #[test]
    fn finite_world_effects_retire_at_native_volume_threshold_and_exempt_global_or_critical() {
        let mut audio = crate::source_audio::speech_tests::audio();
        let event = audio.events.get_mut("click").unwrap();
        event.world = true;
        event.min_range = 0.0;
        event.max_range = 100.0;
        let mut sound = positional_sound();
        // This has no ambient handle. Miles still retires the ordinary 3D
        // sample at its maximum range instead of keeping a silent channel busy.
        assert!(super::playing_volume(&audio, &mut sound, &[]).is_none());
        sound.position = Some(bevy::prelude::Vec3::new(50.0, 0.0, 0.0));
        assert_eq!(
            super::playing_volume(&audio, &mut sound, &[]),
            Some(bevy::audio::Volume::Linear(0.281_25))
        );
        sound.position = Some(bevy::prelude::Vec3::new(100.0, 0.0, 0.0));
        audio.events.get_mut("click").unwrap().priority = 4;
        assert_eq!(
            super::playing_volume(&audio, &mut sound, &[]),
            Some(bevy::audio::Volume::Linear(0.0))
        );
        audio.events.get_mut("click").unwrap().priority = 2;
        audio.events.get_mut("click").unwrap().restrictions = data::ST_GLOBAL;
        audio.settings.global_range = [0.0, 100.0];
        assert_eq!(
            super::playing_volume(&audio, &mut sound, &[]),
            Some(bevy::audio::Volume::Linear(0.0))
        );
        audio.events.get_mut("click").unwrap().restrictions = 0;
        sound.position = None;
        assert_eq!(
            super::playing_volume(&audio, &mut sound, &[]),
            Some(bevy::audio::Volume::Linear(0.2))
        );
    }

    #[test]
    fn native_retirement_divisor_uses_2d_volume_only_when_3d_volume_is_positive() {
        let mut audio = crate::source_audio::speech_tests::audio();
        audio.events.get_mut("click").unwrap().world = true;
        audio.events.get_mut("click").unwrap().max_range = 100.0;
        let mut sound = positional_sound();
        sound.position = Some(bevy::prelude::Vec3::ZERO);
        audio.settings.world_volume = 0.003;
        // 0.003 / 0.2 = 0.015, below AudioSettings' 0.02 threshold.
        assert!(super::playing_volume(&audio, &mut sound, &[]).is_none());
        audio.settings.sound_volume = 0.1;
        assert!(super::playing_volume(&audio, &mut sound, &[]).is_some());
        audio.settings.world_volume = 0.0;
        assert!(super::playing_volume(&audio, &mut sound, &[]).is_none());
    }

    fn delayed_audio() -> super::SourceAudio {
        let mut audio = crate::source_audio::speech_tests::audio();
        let mut event = data::default_event();
        event.name = "weather-loop".into();
        event.volume = 1.0;
        event.control = data::LOOP | data::ALL | data::RANDOM;
        event.attack = vec!["click".into()];
        event.sounds = vec!["first".into(), "second".into(), "click".into()];
        event.decay = vec!["click".into()];
        event.pitch = [0.8, 1.2];
        event.volume_shift = -0.2;
        event.delay = [100.0; 2];
        audio.events.insert(event.name.clone(), event);
        audio.queue("weather-loop", Some(7), None, None, false);
        audio
    }

    #[cfg(local_validation)]
    include!(concat!(
        env!("GENERALS_LOCAL_VALIDATION"),
        "/client/source_audio/playback/remaining_installed.rs"
    ));

    #[test]
    fn loop_request_threshold_and_update_count_keep_native_f32_milliseconds() {
        let mut request = delayed_audio().requests.pop().unwrap();
        request.delay_ms = super::super::looping::FRAME_MS;
        assert!(!super::request_ready(&mut request));
        assert_eq!(request.delay_ms.to_bits(), 0.0_f32.to_bits());
        assert!(super::request_ready(&mut request));
        request.delay_ms = f32::from_bits(super::super::looping::FRAME_MS.to_bits() - 1);
        assert!(super::request_ready(&mut request));
        // The pinned engine updates audio even when logic does not advance.
        // Declared milliseconds are not a wall-clock guarantee at high FPS.
        for looping in [true, false] {
            if !looping {
                request.looping = None;
            }
            for (delay, updates, remaining) in [
                (60_000.0, 1800, 0x3f4e_6380),
                (100_000.0, 2999, 0x41fd_55c6),
            ] {
                request.delay_ms = delay;
                for _ in 0..updates {
                    assert!(!super::request_ready(&mut request));
                }
                assert!(super::request_ready(&mut request));
                assert_eq!(request.delay_ms.to_bits(), remaining);
            }
        }
    }

    #[test]
    fn map_retirement_removes_both_stream_types_and_preserves_non_audio_entities() {
        use bevy::prelude::*;
        let mut world = World::new();
        let ordinary = world
            .spawn(AudioPlayer::<AudioSource>(Handle::default()))
            .id();
        let sequence = world
            .spawn(AudioPlayer::<super::Sequence>(Handle::default()))
            .id();
        let engine = world.spawn_empty().id();
        crate::source_audio::retire_map_players(&mut world);
        assert!(world.get_entity(ordinary).is_err());
        assert!(world.get_entity(sequence).is_err());
        assert!(world.get_entity(engine).is_ok());
    }

    fn speech_output(output: super::Output, mut audio: bevy::prelude::ResMut<super::SourceAudio>) {
        let super::Output {
            mut commands,
            mut assets,
            mut playing,
            ..
        } = output;
        let streams = playing
            .iter()
            .filter_map(|(entity, event, _)| audio.events[&event.event].speech.then_some(entity))
            .collect();
        let active = playing
            .iter()
            .filter(|(_, event, _)| !audio.events[&event.event].speech)
            .map(|(entity, sound, _)| Active {
                entity,
                event: sound.event.clone(),
                object: sound.object,
                positional: sound.position.is_some(),
                voice: audio.events[&sound.event].voice,
                priority: audio.events[&sound.event].priority,
                serial: sound.serial,
            })
            .collect();
        super::play_requests(
            &mut commands,
            &mut assets,
            &mut audio,
            &mut playing,
            active,
            streams,
        );
    }

    #[test]
    fn spawned_world_player_decodes_stereo_pcm_with_source_gain_once() {
        use bevy::{audio::Decodable, prelude::*};
        use rodio::Source;
        let mut app = App::new();
        let mut audio = crate::source_audio::speech_tests::audio();
        audio.settings.world_volume = 0.5;
        audio.set_listener(Vec3::ZERO, Vec3::new(0.0, 1.0, 1.0));
        let event = audio.events.get_mut("click").unwrap();
        event.world = true;
        event.min_range = 100.0;
        event.max_range = 200.0;
        audio.fx("click", [10.0, 0.0, 0.0], true);
        app.init_resource::<Assets<super::Sequence>>()
            .insert_resource(audio)
            .add_systems(Update, speech_output);
        app.update();
        let world = app.world_mut();
        let mut query = world.query::<(&AudioPlayer<super::Sequence>, &PlaybackSettings)>();
        let (player, settings) = query.single(world).unwrap();
        let sequence = world
            .resource::<Assets<super::Sequence>>()
            .get(&player.0)
            .unwrap();
        let decoder = sequence.decoder();
        assert_eq!(decoder.channels().get(), 2);
        let output: Vec<_> = decoder.amplify(settings.volume.to_linear()).collect();
        assert_eq!(output.len(), 64);
        for frame in output.chunks_exact(2) {
            assert_eq!(frame, [0.0, 0.05]);
        }
    }

    #[test]
    fn speech_can_share_saturated_samples_without_retiring_an_effect() {
        use bevy::prelude::*;
        let mut app = App::new();
        let mut audio = crate::source_audio::speech_tests::audio();
        audio.settings.sample_counts[0] = 1;
        audio.events.get_mut("first").unwrap().priority = 1;
        audio.ui("click");
        app.init_resource::<Assets<super::Sequence>>()
            .insert_resource(audio)
            .add_systems(Update, speech_output);
        app.update();
        app.world_mut()
            .resource_mut::<super::SourceAudio>()
            .speech("first", true);
        app.update();
        let world = app.world_mut();
        let mut names: Vec<_> = world
            .query::<&super::Playing>()
            .iter(world)
            .map(|sound| sound.event.as_str())
            .collect();
        names.sort_unstable();
        assert_eq!(names, ["click", "first"]);
    }

    #[test]
    fn same_update_priority_eviction_reaches_new_players_in_both_sample_pools() {
        use bevy::prelude::*;
        // Miles playAudioEvent appends each new sample before the next request.
        // With two channels, the high-priority third request replaces the oldest
        // tied low-priority sample; equal priority cannot replace either one.
        for positional in [false, true] {
            for (priority, expected) in [
                (1, ["low_first", "low_second"]),
                (3, ["high", "low_second"]),
            ] {
                let mut app = App::new();
                let mut audio = crate::source_audio::speech_tests::audio();
                audio.settings.sample_counts = [2, 2];
                for (name, level) in [("low_first", 1), ("low_second", 1), ("high", priority)] {
                    let mut event = audio.events["click"].clone();
                    event.name = name.into();
                    event.priority = level;
                    event.world = positional;
                    event.limit = 0;
                    event.max_range = 100.0;
                    audio.events.insert(name.into(), event);
                    let _ = audio.queue(name, None, positional.then_some(Vec3::ZERO), None, false);
                }
                app.init_resource::<Assets<super::Sequence>>()
                    .insert_resource(audio)
                    .add_systems(Update, speech_output);
                app.update();
                let world = app.world_mut();
                let mut query = world.query::<(&super::Playing, &AudioPlayer<super::Sequence>)>();
                let mut names: Vec<_> = query
                    .iter(world)
                    .map(|(sound, _)| sound.event.as_str())
                    .collect();
                names.sort_unstable();
                assert_eq!(
                    names, expected,
                    "positional={positional}, priority={priority}"
                );
                assert!(
                    query
                        .iter(world)
                        .all(|(sound, _)| sound.position.is_some() == positional)
                );
            }
        }
    }

    #[test]
    fn queued_effects_do_not_consume_native_speech_admission_capacity() {
        use bevy::prelude::*;
        let mut app = App::new();
        let mut audio = crate::source_audio::speech_tests::audio();
        audio.settings.sample_counts[0] = 1;
        audio.ui("click");
        audio.speech("first", true);
        app.init_resource::<Assets<super::Sequence>>()
            .insert_resource(audio)
            .add_systems(Update, speech_output);
        app.update();
        let world = app.world_mut();
        assert_eq!(world.query::<&super::Playing>().iter(world).count(), 2);
    }

    #[test]
    fn speech_still_requires_open_capacity_or_a_lower_priority_active_sample() {
        let mut event = data::default_event();
        event.speech = true;
        event.priority = 1;
        assert!(!super::speech_can_play(
            &event,
            &[playing("busy", 8, false)],
            [1, 25]
        ));
        assert!(super::speech_can_play(
            &event,
            &[playing("busy", 8, false)],
            [2, 25]
        ));
    }

    #[test]
    fn failed_stream_open_releases_protection_and_does_not_leave_a_pending_player() {
        use bevy::prelude::*;
        let mut app = App::new();
        let mut audio = crate::source_audio::speech_tests::audio();
        audio.speech("first", false);
        app.init_resource::<Assets<super::Sequence>>()
            .insert_resource(audio)
            .add_systems(PostUpdate, speech_output)
            .add_systems(Last, super::retire_failed_audio);
        app.update();
        let mut audio = app.world_mut().resource_mut::<super::SourceAudio>();
        assert!(!audio.speech_disallowed);
        audio.speech("second", false);
        assert_eq!(audio.requests.len(), 1);
        let world = app.world_mut();
        assert_eq!(world.query::<&super::Playing>().iter(world).count(), 0);
    }

    #[test]
    fn exclusive_speech_retires_pending_streams_before_backend_attachment() {
        use bevy::prelude::*;
        let mut app = App::new();
        let mut audio = crate::source_audio::speech_tests::audio();
        audio.speech("first", true);
        audio.speech("second", false);
        app.init_resource::<Assets<super::Sequence>>()
            .insert_resource(audio)
            .add_systems(Update, speech_output);
        app.update();
        assert!(
            app.world()
                .resource::<super::SourceAudio>()
                .speech_disallowed
        );
        let world = app.world_mut();
        let names: Vec<_> = world
            .query::<&super::Playing>()
            .iter(world)
            .map(|event| event.event.as_str())
            .collect();
        assert_eq!(names, ["second"]);
        assert_eq!(
            world
                .query::<&AudioPlayer<super::Sequence>>()
                .iter(world)
                .count(),
            1
        );
    }

    #[test]
    fn already_queued_overlap_still_plays_after_exclusive_speech_starts() {
        use bevy::prelude::*;
        let mut app = App::new();
        let mut audio = crate::source_audio::speech_tests::audio();
        audio.speech("first", false);
        audio.speech("second", true);
        app.init_resource::<Assets<super::Sequence>>()
            .insert_resource(audio)
            .add_systems(Update, speech_output);
        app.update();
        let mut audio = app.world_mut().resource_mut::<super::SourceAudio>();
        assert!(audio.speech_disallowed);
        audio.speech("first", true);
        assert!(audio.requests.is_empty());
        let world = app.world_mut();
        assert_eq!(world.query::<&super::Playing>().iter(world).count(), 2);
    }

    fn reset_speech(
        mut commands: bevy::prelude::Commands,
        mut audio: bevy::prelude::ResMut<super::SourceAudio>,
        mut playing: super::Sounds,
    ) {
        super::reset_generation(&mut audio, 1, &mut commands, &mut playing);
    }

    #[test]
    fn restart_clears_speech_protection_pending_audio_and_old_players() {
        use bevy::prelude::*;
        let mut app = App::new();
        let mut audio = crate::source_audio::speech_tests::audio();
        audio.apply_volumes(0.5, 0.25, 0.75, 0.5);
        audio.shell_script_audio(
            &generals_sim::skirmish::map_scripts::Presentation::SoundVolume(50.0),
        );
        audio.shell_script_audio(
            &generals_sim::skirmish::map_scripts::Presentation::SpeechVolume(20.0),
        );
        audio.speech("first", false);
        app.init_resource::<Assets<super::Sequence>>()
            .insert_resource(audio)
            .add_systems(Update, speech_output);
        app.update();
        app.world_mut()
            .resource_mut::<super::SourceAudio>()
            .ui("click");
        app.add_systems(Update, reset_speech.before(speech_output));
        app.update();
        let audio = app.world().resource::<super::SourceAudio>();
        assert_eq!(audio.generation, 1);
        assert_eq!(audio.settings.sound_volume.to_bits(), 0.25_f32.to_bits());
        assert_eq!(audio.settings.world_volume.to_bits(), 0.75_f32.to_bits());
        assert_eq!(audio.settings.speech_volume.to_bits(), 0.5_f32.to_bits());
        assert!(!audio.speech_disallowed);
        assert!(audio.requests.is_empty());
        let world = app.world_mut();
        assert_eq!(world.query::<&super::Playing>().iter(world).count(), 0);
    }

    fn request() -> Request {
        Request {
            handle: None,
            uninterruptible: false,
            event: "voice".to_owned(),
            object: Some(7),
            projectile: None,
            orbital: None,
            position: None,
            samples: Vec::new(),
            looping: None,
            #[cfg(local_validation)]
            sample_names: Vec::new(),
            pitch: 1.0,
            volume: 1.0,
            volume_shift: 1.0,
            delay_ms: 0.0,
        }
    }

    fn playing(name: &str, object: usize, voice: bool) -> Active {
        Active {
            entity: Entity::PLACEHOLDER,
            event: name.to_owned(),
            object: Some(object),
            positional: false,
            voice,
            priority: 1,
            serial: 0,
        }
    }

    #[test]
    fn same_object_voice_is_suppressed_but_weapon_is_not_a_voice() {
        let mut event = data::default_event();
        event.voice = true;
        event.priority = 3;
        assert!(matches!(
            admission(
                &event,
                &request(),
                &[playing("previous", 7, true)],
                &super::Started::default(),
                [4, 25]
            ),
            Admission::Reject
        ));
        assert!(!matches!(
            admission(
                &event,
                &request(),
                &[playing("weapon", 7, false)],
                &super::Started::default(),
                [4, 25]
            ),
            Admission::Reject
        ));
        assert!(!matches!(
            admission(
                &event,
                &request(),
                &[playing("other", 8, true)],
                &super::Started::default(),
                [4, 25]
            ),
            Admission::Reject
        ));
    }

    #[test]
    fn immediate_pending_voices_do_not_trigger_active_voice_exclusion() {
        let mut event = data::default_event();
        event.voice = true;
        event.limit = 1;
        assert!(matches!(
            admission(
                &event,
                &request(),
                &[],
                &super::Started {
                    requests: vec!["selection".into()],
                    ..Default::default()
                },
                [4, 25]
            ),
            Admission::Play
        ));
        assert!(matches!(
            admission(
                &event,
                &request(),
                &[playing("selection", 7, true)],
                &super::Started::default(),
                [4, 25]
            ),
            Admission::Reject
        ));
    }

    #[test]
    fn interrupt_replaces_oldest_but_cannot_exceed_same_frame_limit() {
        let mut event = data::default_event();
        event.control = data::INTERRUPT;
        event.limit = 1;
        assert!(matches!(admission(
                &event,
                &request(),
                &[playing("voice", 9, false)],
                &super::Started::default(),
                [4, 25]
            ), Admission::Replace(entity) if entity == Entity::PLACEHOLDER));
        assert!(matches!(
            admission(
                &event,
                &request(),
                &[],
                &super::Started {
                    requests: vec!["voice".into()],
                    ..Default::default()
                },
                [4, 25]
            ),
            Admission::Reject
        ));
    }

    #[test]
    fn interrupt_limit_counts_only_matching_events_and_replaces_oldest_match() {
        let mut world = World::new();
        let mut active = [
            playing("voice", 7, false),
            playing("other", 8, false),
            playing("voice", 9, false),
        ];
        for (sound, serial) in active.iter_mut().zip([8, 1, 3]) {
            sound.entity = world.spawn_empty().id();
            sound.serial = serial;
        }
        let mut event = data::default_event();
        event.control = data::INTERRUPT;
        event.limit = 3;
        assert!(matches!(
            admission(
                &event,
                &request(),
                &active,
                &super::Started::default(),
                [4, 25]
            ),
            Admission::Play
        ));
        let pending = super::Started {
            requests: vec!["voice".into(), "other".into()],
            ..Default::default()
        };
        assert!(matches!(
            admission(&event, &request(), &active, &pending, [4, 25]),
            Admission::Replace(entity) if entity == active[2].entity
        ));
        event.limit = 1;
        assert!(matches!(
            admission(&event, &request(), &active, &pending, [4, 25]),
            Admission::Reject
        ));
    }

    #[test]
    fn saturated_channel_requires_strictly_lower_priority_victim() {
        let mut event = data::default_event();
        event.priority = 1;
        assert!(matches!(
            admission(
                &event,
                &request(),
                &[playing("other", 8, false)],
                &super::Started::default(),
                [1, 25]
            ),
            Admission::Reject
        ));
        event.priority = 2;
        assert!(matches!(admission(
                &event,
                &request(),
                &[playing("other", 8, false)],
                &super::Started::default(),
                [1, 25]
            ), Admission::Replace(entity) if entity == Entity::PLACEHOLDER));
    }
}
