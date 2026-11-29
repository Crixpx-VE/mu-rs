//! Smoke tests for every registered kind: each one is created through the engine (with and
//! without an owner character, for several subtypes), ticked like the game does and drawn, and
//! nothing may panic or produce non-finite positions.

use std::sync::Arc;

use bevy::math::Vec3;
use bevy::prelude::Entity;

use super::core::*;
use super::sim::{self, Actors, FxWorld};
use crate::terrain::TerrainLights;

fn registry() -> Registry {
    let mut r = Registry::default();
    super::kinds::register_all(&mut r);
    r
}

/// The hero, standing at (12800, 12800) with 80 identity bones (enough for any bone index the
/// kinds use) and a sword.
fn actors() -> (Actors, Entity) {
    let e = Entity::PLACEHOLDER;
    let identity: mu_data::bmd::Mat34 = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]];
    let actor = Actor {
        ty: MODEL_PLAYER,
        position: Vec3::new(12800.0, 12800.0, 0.0),
        angle: Vec3::new(0.0, 0.0, 45.0),
        scale: 1.0,
        bones: Arc::new(vec![identity; 80]),
        action: 0,
        frame: 0.0,
        weapon: Some((MODEL_SWORD, 0)),
        weapon_bone: 33,
        live: true,
        pos_sword: Vec3::new(12850.0, 12850.0, 100.0),
        ..Default::default()
    };
    let mut a = Actors::default();
    a.map.insert(e, actor);
    a.hero = Some(e);
    (a, e)
}

const SUBTYPES: [i32; 8] = [0, 1, 2, 3, 4, 5, 10, 20];
const TICKS: usize = 120;
/// `WorldActive` values the kinds branch on: Lorencia (0), Kalima 1 (24, `InHellas`) and
/// Kanturu 3 (39).
const WORLDS: [i32; 3] = [0, 24, 39];

fn tex_info(_id: i32) -> Option<TexInfo> {
    Some(TexInfo { width: 64.0, height: 64.0, components: 4 })
}

/// Ticks `world` like the game and draws every frame; checks positions stay finite.
fn run(world: &mut FxWorld, registry: &Registry, actors: &Actors, world_active: i32, what: &str) {
    let mut lights = TerrainLights::default();
    let models = super::model_data::ModelData::default();
    let draw_ctx = DrawCtx { world_time: 0.0, tex_info: &tex_info, actors: &actors.map, world_active, models: &models, terrain: None, render_level: 4 };
    for t in 0..TICKS {
        sim::step(world, registry, actors, None, &mut lights, t as f32 * 40.0, world_active);
        let mut out = DrawList::default();
        for e in &world.effects {
            assert!(e.position.is_finite(), "{what}: effect {} position {:?}", e.ty, e.position);
            match registry.effects.get(&e.ty).and_then(|k| k.draw) {
                Some(draw) => draw(e, &draw_ctx, &mut out),
                None => out.models.push(ModelDraw::of_effect(e)),
            }
        }
        for p in &world.particles {
            assert!(p.position.is_finite(), "{what}: particle {} position {:?}", p.ty, p.position);
            match registry.particles.get(&p.ty).and_then(|k| k.draw) {
                Some(draw) => draw(p, &draw_ctx, &mut out),
                None => default_particle_draw(p, &draw_ctx, &mut out),
            }
        }
        for j in &world.joints {
            assert!(j.position.is_finite(), "{what}: joint {} position {:?}", j.ty, j.position);
        }
    }
}

#[test]
fn no_kind_registered_twice() {
    assert_eq!(registry().duplicates, vec![], "kinds registered by two files (the later one wins)");
}

#[test]
fn every_effect_kind_runs() {
    let registry = registry();
    let (actors, hero) = actors();
    let mut types: Vec<i32> = registry.effects.keys().copied().collect();
    types.sort();
    for &ty in &types {
        for &world_active in &WORLDS {
            for &sub in &SUBTYPES {
                for owner in [None, Some(Target::Actor(hero))] {
                    let mut world = FxWorld::default();
                    let pos = Vec3::new(12900.0, 12900.0, 100.0);
                    let id = 1;
                    world.next_effect_id = id;
                    let mut e = Effect::new(id, ty, pos, Vec3::new(0.0, 0.0, 90.0), Vec3::ONE, sub, owner, -1, 0, 0, 1.0);
                    e.target = owner;
                    world.pending.push(Spawn::Effect(e));
                    run(&mut world, &registry, &actors, world_active, &format!("effect {ty} sub {sub} world {world_active} owner {}", owner.is_some()));
                }
            }
        }
    }
}

#[test]
fn every_particle_kind_runs() {
    let registry = registry();
    let (actors, hero) = actors();
    let mut types: Vec<i32> = registry.particles.keys().copied().collect();
    types.sort();
    for &ty in &types {
        for &sub in &SUBTYPES {
            for owner in [None, Some(Target::Actor(hero))] {
                let mut world = FxWorld::default();
                let pos = Vec3::new(12900.0, 12900.0, 100.0);
                world.pending.push(Spawn::Particle(Particle::new(ty, pos, Vec3::ZERO, Vec3::ONE, sub, 1.0, owner)));
                run(&mut world, &registry, &actors, 0, &format!("particle {ty} sub {sub}"));
            }
        }
    }
}

#[test]
fn every_joint_kind_runs() {
    let registry = registry();
    let (actors, hero) = actors();
    let mut types: Vec<i32> = registry.joints.keys().copied().collect();
    types.sort();
    for &ty in &types {
        for &sub in &SUBTYPES {
            for target in [None, Some(Target::Actor(hero))] {
                let mut world = FxWorld::default();
                let pos = Vec3::new(12900.0, 12900.0, 100.0);
                let to = Vec3::new(13100.0, 13000.0, 120.0);
                world.pending.push(Spawn::Joint(Joint::new(ty, pos, to, Vec3::ZERO, sub, target, 10.0)));
                run(&mut world, &registry, &actors, 0, &format!("joint {ty} sub {sub}"));
            }
        }
    }
}

/// Runs `f` with a `Ctx` over `actors` (hero = `hero`).
fn with_ctx<R>(actors: &Actors, f: impl FnOnce(&mut Ctx) -> R) -> R {
    let registry = registry();
    let mut world = FxWorld::default();
    let mut lights = TerrainLights::default();
    let (mut spawns, mut deletes) = (Vec::new(), Vec::new());
    let positions = std::collections::HashMap::new();
    let FxWorld { rng, sprites, earthquake, next_effect_id, sounds, models, packet_serial, actor_requests, object_blurs, .. } = &mut world;
    let mut ctx = Ctx {
        rng,
        world_time: 0.0,
        terrain: None,
        hero: actors.hero,
        actors: &actors.map,
        effect_positions: &positions,
        spawns: &mut spawns,
        sprites,
        lights: &mut lights,
        earthquake,
        next_effect_id,
        world_active: 0,
        sounds,
        effects: &[],
        deletes: &mut deletes,
        registry: &registry,
        models,
        hero_skills: &[],
        packet_serial,
        hero_current_skill: 0,
        actor_requests,
        object_blurs,
        free: [10, 10, 10],
        depth: 0,
    };
    f(&mut ctx)
}

fn character(kind: i32, key: i32, x: f32) -> Actor {
    Actor { kind, key, position: Vec3::new(x, 12800.0, 0.0), ..Default::default() }
}

/// `CheckCharacterRange` (ZzzEffect.cpp:43-65).
#[test]
fn check_character_range_like_the_original() {
    let (mut actors, hero) = actors();
    let monster = Entity::from_bits(1 << 32 | 5);
    actors.map.insert(monster, character(KIND_MONSTER, 7, 13000.0));
    let at = |x: f32| Vec3::new(x, 12800.0, 50.0);
    // A monster 50 away counts; 150 away does not.
    assert!(with_ctx(&actors, |c| c.check_character_range(at(13050.0), None, 100.0, 0)));
    assert!(!with_ctx(&actors, |c| c.check_character_range(at(13150.0), None, 100.0, 0)));
    // Not the owner.
    assert!(!with_ctx(&actors, |c| c.check_character_range(at(13050.0), Some(Target::Actor(monster)), 100.0, 0)));
    // `Kind` skips that kind.
    assert!(!with_ctx(&actors, |c| c.check_character_range(at(13050.0), None, 100.0, KIND_MONSTER)));
    // The hero (at 12800) only counts for `KIND_MONSTER` checks.
    assert!(!with_ctx(&actors, |c| c.check_character_range(at(12810.0), None, 50.0, 0)));
    assert!(with_ctx(&actors, |c| c.check_character_range(at(12810.0), None, 50.0, KIND_MONSTER)));
    // Dead characters do not count.
    actors.map.get_mut(&monster).unwrap().dead = true;
    assert!(!with_ctx(&actors, |c| c.check_character_range(at(13050.0), None, 100.0, 0)));
}

/// `SpinMonstersInTornado` (MuMain ZzzEffect.cpp:106-116): live, visible, not dying monsters in
/// reach; no players or NPCs.
#[test]
fn spin_monsters_in_tornado_picks_the_monsters_in_reach() {
    let (mut actors, _) = actors();
    let (near, far, npc, dead) = (Entity::from_bits(1 << 32 | 5), Entity::from_bits(1 << 32 | 6), Entity::from_bits(1 << 32 | 7), Entity::from_bits(1 << 32 | 8));
    actors.map.insert(near, character(KIND_MONSTER, 7, 13000.0));
    actors.map.insert(far, character(KIND_MONSTER, 8, 13300.0));
    actors.map.insert(npc, character(KIND_NPC, 9, 13010.0));
    actors.map.insert(dead, Actor { dead: true, ..character(KIND_MONSTER, 10, 13020.0) });
    let spun = with_ctx(&actors, |c| {
        c.spin_monsters_in_tornado(Vec3::new(13050.0, 12800.0, 0.0), 150.0);
        c.actor_requests.clone()
    });
    assert_eq!(spun, vec![ActorRequest { actor: near, change: ActorChange::Spin }]);
}

/// Nova's charge (`MoveCharacterVisual`, MuMain ZzzCharacter.cpp:5736-5757): `m_bySkillCount + 1`
/// lights on each even bone below 40 and the three `CreateForce` trails, every tick; nothing standing.
#[test]
fn nova_charge_lights_the_bones() {
    let registry = registry();
    let (mut actors, hero) = actors();
    let mut lights = TerrainLights::default();
    let count = |world: &FxWorld| {
        let lights = world.particles.iter().filter(|p| p.ty == BITMAP_LIGHT && p.sub_type == 6).count();
        let force = world.joints.iter().filter(|j| j.ty == BITMAP_JOINT_HEALING && j.sub_type == 8).count();
        (lights, force)
    };
    let mut world = FxWorld::default();
    sim::step(&mut world, &registry, &actors, None, &mut lights, 0.0, 0);
    assert_eq!(count(&world), (0, 0));
    let a = actors.map.get_mut(&hero).unwrap();
    a.action = crate::fx::tables::ids::PLAYER_SKILL_HELL_BEGIN as usize;
    a.skill_count = 2;
    let mut world = FxWorld::default();
    sim::step(&mut world, &registry, &actors, None, &mut lights, 0.0, 0);
    assert_eq!(count(&world), (20 * 3, 3));
}

/// Fire Slash (MuMain ZzzCharacter.cpp:2778-2813): from frame 3 of the wheel the caster gets
/// `BITMAP_SWORD_FORCE`, whose first tick leaves the `BITMAP_JOINT_FORCE` arc with its tails.
#[test]
fn fire_slash_leaves_the_sword_trail() {
    use crate::fx::tables::ids::PLAYER_ATTACK_SKILL_WHEEL;
    let wheel = PLAYER_ATTACK_SKILL_WHEEL as usize;
    let registry = registry();
    let (mut actors, hero) = actors();
    let mut lights = TerrainLights::default();
    let mut world = FxWorld::default();
    world.casts.push(Cast::new(hero, AT_SKILL_FIRE_SLASH, None, Vec3::ZERO));
    // The wheel already ended when the server's answer came: standing, past frame 3.
    let a = actors.map.get_mut(&hero).unwrap();
    a.action = 0;
    a.frame = 5.0;
    let (mut most_tails, mut fast) = (0, false);
    for t in 0..40 {
        sim::step(&mut world, &registry, &actors, None, &mut lights, t as f32 * 40.0, 0);
        // `apply_actor_requests`: the wheel starts again from frame 0 and plays at 0.24 (no attack
        // speed) until the slash makes it faster.
        let a = actors.map.get_mut(&hero).unwrap();
        for r in std::mem::take(&mut world.actor_requests) {
            match r.change {
                ActorChange::SetAction(n) if a.action != n => {
                    a.action = n;
                    a.frame = 0.0;
                }
                ActorChange::PlaySpeed(s) => {
                    assert!(s >= 0.54, "wheel speed {s}");
                    fast = true;
                }
                _ => {}
            }
        }
        if a.action == wheel {
            a.frame += 0.24;
        }
        for j in world.joints.iter().filter(|j| j.ty == BITMAP_JOINT_FORCE) {
            most_tails = most_tails.max(j.tails.len());
        }
    }
    assert_eq!(actors.map[&hero].action, wheel);
    assert!(fast, "the wheel was not sped up");
    assert!(most_tails > 8, "the trail got {most_tails} tails");
}

/// Soul Barrier (MuMain ZzzCharacter.cpp:4971-4990): five spears around the target, and a second
/// cast replaces them instead of adding five more.
#[test]
fn soul_barrier_spears_replace_the_old_ones() {
    let registry = registry();
    let (mut actors, hero) = actors();
    let a = actors.map.get_mut(&hero).unwrap();
    a.action = crate::fx::tables::ids::PLAYER_SKILL_HAND1 as usize;
    a.frame = 6.0;
    let mut lights = TerrainLights::default();
    let mut world = FxWorld::default();
    let spears = |world: &FxWorld| world.joints.iter().filter(|j| j.live && j.ty == MODEL_SPEARSKILL && j.sub_type == 0).count();
    for cast in 0..2 {
        world.casts.push(Cast::new(hero, 16, Some(Target::Actor(hero)), Vec3::ZERO));
        for t in 0..16 {
            sim::step(&mut world, &registry, &actors, None, &mut lights, (cast * 16 + t) as f32 * 40.0, 0);
        }
        assert_eq!(spears(&world), 5, "after cast {cast}");
    }
}

/// `CreateObjectBlur` / `MoveObjectBlurs` (MuMain ZzzEffectBlurSpark.cpp:288-364): one trail per
/// owner and subtype; each tick drops the two oldest points and doubles the newest; it dies 30 ticks
/// after it started however many points it gets.
#[test]
fn object_blurs_like_the_original() {
    let (actors, _) = actors();
    let mut blurs = with_ctx(&actors, |c| {
        for i in 0..5 {
            c.create_object_blur(7, Vec3::splat(i as f32), Vec3::ZERO, Vec3::ONE, 2, false, 1);
            c.create_object_blur(7, Vec3::splat(i as f32), Vec3::ZERO, Vec3::ONE, 5, false, 3);
        }
        c.object_blurs.clone()
    });
    assert_eq!(blurs.len(), 2);
    assert_eq!(blurs[0].p1.len(), 5);
    assert_eq!(blurs[0].p1[0], Vec3::splat(4.0));
    assert_eq!(blurs[1].texture(), BITMAP_LAVA);
    let b = &mut blurs[0];
    b.age();
    assert_eq!(b.p1, vec![Vec3::splat(4.0), Vec3::splat(4.0), Vec3::splat(3.0), Vec3::splat(2.0)]);
    for _ in 1..30 {
        b.add_sample(Vec3::ONE, Vec3::ZERO);
        b.age();
    }
    assert!(!b.live, "still alive after 30 ticks");
}

/// Flame Strike's three trails (MuMain MoveHandlers.cpp:7867-7894) with the real `FlameStrike.bmd`.
/// Needs the game data: set `MU_DATA` to the client's `Data` folder (skipped otherwise).
#[test]
fn flame_strike_leaves_its_trails() {
    let Some(data) = std::env::var_os("MU_DATA") else { return };
    use crate::fx::tables::ids::PLAYER_SKILL_FLAMESTRIKE;
    let registry = registry();
    let (mut actors, hero) = actors();
    let mut lights = TerrainLights::default();
    let mut world = FxWorld { models: super::model_data::ModelData::new(data.into()), ..Default::default() };
    let a = actors.map.get_mut(&hero).unwrap();
    a.action = PLAYER_SKILL_FLAMESTRIKE as usize;
    world.pending.push(Spawn::Effect(Effect::new(1, MODEL_EFFECT_FLAME_STRIKE, a.position, a.angle, Vec3::ONE, 0, Some(Target::Actor(hero)), -1, 0, 0, 1.0)));
    let mut most = (0, 0);
    for t in 0..30 {
        actors.map.get_mut(&hero).unwrap().frame = t as f32 * 0.69;
        sim::step(&mut world, &registry, &actors, None, &mut lights, t as f32 * 40.0, 0);
        most.0 = most.0.max(world.object_blurs.len());
        most.1 = most.1.max(world.object_blurs.iter().map(|b| b.p1.len()).max().unwrap_or(0));
    }
    assert_eq!(most.0, 3, "trails");
    assert!(most.1 > 50, "points {}", most.1);
}

/// `AttackCharacterRange` (MuMain ZzzEffect.cpp:118-121): stubbed, the client never reports hits,
/// not even with a monster right there.
#[test]
fn attack_character_range_reports_nothing() {
    let (mut actors, _) = actors();
    actors.map.insert(Entity::from_bits(1 << 32 | 5), character(KIND_MONSTER, 7, 13000.0));
    let at = Vec3::new(13000.0, 12800.0, 0.0);
    assert!(!with_ctx(&actors, |c| c.attack_character_range(0, at, 100.0, 3, -1)));
}
