//! Effects engine (particles, sprites, trails, model effects) translated from MuMain.
//!
//! - `core.rs`: the original's objects and the context (`Ctx`) with `CreateParticle`, `rand()`...
//! - `sim.rs`: the 25 Hz tick (`MoveEffects`, `MoveJoints`, `MoveParticles`).
//! - `draw.rs` / `models.rs`: drawing, interpolated between ticks.
//! - `kinds/`: the code for each kind (`BITMAP_FIRE`, `MODEL_SKILL_WHEEL1`...), one family per
//!   file, which registers its functions in the [`core::Registry`].
//! - `tables/`: tables generated from MuMain with `tools/gen_fx_tables.py` (constants, textures, models).

// Much of the original is only used by some effect kinds.
#![allow(dead_code, unused_imports, unused_variables, unused_mut, clippy::too_many_arguments)]

pub mod core;
pub mod draw;
pub mod kinds;
pub mod material;
pub mod model_data;
pub mod models;
pub mod sim;
pub mod textures;
#[cfg(test)]
mod smoke_tests;

pub mod tables {
    pub mod bitmaps;
    pub mod ids;
    pub mod models;
}

use bevy::prelude::*;

use crate::Args;

pub use self::core::{Actor, Target};
pub use self::sim::{ActorState, FxWorld};

pub struct FxPlugin;

impl Plugin for FxPlugin {
    fn build(&self, app: &mut App) {
        let mut registry = core::Registry::default();
        kinds::register_all(&mut registry);
        app.add_plugins(material::FxMaterialPlugin)
            // The original logic runs at 25 ticks per second (`REFERENCE_FPS`): everything using
            // `FixedUpdate` (effects, skills, birds...) depends on this. Bevy defaults to 64.
            .insert_resource(Time::<Fixed>::from_hz(sim::TICKS_PER_SECOND as f64))
            .insert_resource(registry)
            .init_resource::<sim::FxWorld>()
            .init_resource::<sim::Actors>()
            .init_resource::<draw::FrameDraw>()
            .init_resource::<draw::Batches>()
            .add_systems(Startup, |mut commands: Commands, args: Res<Args>, mut images: ResMut<Assets<Image>>, mut world: ResMut<sim::FxWorld>| {
                commands.insert_resource(textures::FxTextures::new(args.data.clone()));
                commands.insert_resource(models::FxModels::new(args.data.clone()));
                world.models = model_data::ModelData::new(args.data.clone());
                let _ = images.add(textures::white_image());
            })
            .add_systems(FixedUpdate, (sim::gather_actors, sim::tick).chain())
            .add_systems(Update, apply_actor_requests)
            .add_systems(
                PostUpdate,
                (draw::collect, draw::render_quads, models::render_models)
                    .chain()
                    .after(crate::camera::CameraMoved)
                    .before(TransformSystems::Propagate),
            );
    }
}

/// On map change: no effects, map objects or characters from the previous map.
pub fn reset(mut world: ResMut<FxWorld>, mut actors: ResMut<sim::Actors>) {
    let next_effect_id = world.next_effect_id;
    let models = std::mem::take(&mut world.models);
    let hero_skills = std::mem::take(&mut world.hero_skills);
    // `CharacterMachine` lives on across maps (`PacketSerial` is only zeroed by its `Init`).
    let (packet_serial, hero_current_skill) = (world.packet_serial, world.hero_current_skill);
    *world = FxWorld { next_effect_id, models, hero_skills, packet_serial, hero_current_skill, ..default() };
    *actors = sim::Actors::default();
}

/// Applies the changes the effects asked of characters ([`core::ActorChange`]) during the ticks.
pub fn apply_actor_requests(
    mut world: ResMut<FxWorld>,
    mut monsters: Query<&mut crate::monsters::Monster>,
    mut heroes: Query<&mut crate::character::Player>,
    mut remotes: Query<&mut crate::remote::RemotePlayer>,
) {
    use core::ActorChange;
    for r in std::mem::take(&mut world.actor_requests) {
        match r.change {
            ActorChange::Spin => {
                if let Ok(mut m) = monsters.get_mut(r.actor) {
                    m.spin_in_tornado();
                }
            }
            ActorChange::Stop => {
                // `SetPlayerStop(Hero)`: the standing action of its current gear.
                if let Ok(mut p) = heroes.get_mut(r.actor)
                    && !p.dead
                {
                    p.casting = None;
                    p.action = p.stop;
                    p.frame = 0.0;
                }
            }
            ActorChange::SetAction(a) => {
                if let Ok(mut p) = heroes.get_mut(r.actor) {
                    if !p.dead {
                        crate::combat::set_action(&mut p, a);
                    }
                } else if let Ok(mut rp) = remotes.get_mut(r.actor) {
                    rp.keep_or_set_action(a);
                }
            }
            ActorChange::PlaySpeed(s) => {
                if let Ok(mut p) = heroes.get_mut(r.actor) {
                    if p.casting.is_some() {
                        p.casting = Some(s * sim::TICKS_PER_SECOND);
                    }
                } else if let Ok(mut rp) = remotes.get_mut(r.actor) {
                    rp.set_play_speed(s);
                }
            }
        }
    }
}

/// Request an effect from outside the engine (characters, map objects): created on the next tick.
pub fn request(world: &mut FxWorld, spawn: core::Spawn) {
    world.pending.push(spawn);
}

/// `CreateEffect(Type, Position, Angle, Light, SubType, Owner)` from outside the engine (MU
/// coordinates, angles in degrees): created on the next tick, with its own id.
pub fn request_effect(world: &mut FxWorld, ty: i32, position: Vec3, angle: Vec3, light: Vec3, sub_type: i32, owner: Option<core::Target>) {
    world.next_effect_id += 1;
    let e = core::Effect::new(world.next_effect_id, ty, position, angle, light, sub_type, owner, -1, 0, 0, 1.0);
    world.pending.push(core::Spawn::Effect(e));
}
