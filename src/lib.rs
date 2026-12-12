#![feature(proc_macro_hygiene)]

use std::sync::atomic::{AtomicU8, AtomicBool, Ordering};
use smash::app::lua_bind::*;
use smash::lib::lua_const::*;
use smashline::*;
use skyline::nn::hid::{NpadButton, NpadId, NpadHandheldState, GetNpadStates};

static LAST_SKIN: [AtomicU8; 8] = [
    AtomicU8::new(255), AtomicU8::new(255), AtomicU8::new(255), AtomicU8::new(255),
    AtomicU8::new(255), AtomicU8::new(255), AtomicU8::new(255), AtomicU8::new(255),
];

static RESTORE_FLAG: [AtomicBool; 8] = [
    AtomicBool::new(false), AtomicBool::new(false), AtomicBool::new(false), AtomicBool::new(false),
    AtomicBool::new(false), AtomicBool::new(false), AtomicBool::new(false), AtomicBool::new(false),
];

static IN_BATTLE: AtomicBool = AtomicBool::new(false);

static R_QUEUE: [AtomicU8; 8] = [
    AtomicU8::new(0), AtomicU8::new(0), AtomicU8::new(0), AtomicU8::new(0),
    AtomicU8::new(0), AtomicU8::new(0), AtomicU8::new(0), AtomicU8::new(0),
];

static mut LAST_PAD: [u64; 8] = [0; 8];

#[smashline::main_frame]
fn record_skin(fighter: &mut L2CFighterCommon) {
    unsafe {
        IN_BATTLE.store(true, Ordering::Relaxed);
        let slot = WorkModule::get_int(
            fighter.module_accessor,
            *FIGHTER_INSTANCE_WORK_ID_INT_ENTRY_ID,
        ) as usize;

        if slot < 8 {
            let skin = WorkModule::get_int(
                fighter.module_accessor,
                *FIGHTER_INSTANCE_WORK_ID_INT_COLOR,
            ) as u8;

            LAST_SKIN[slot].store(skin, Ordering::Relaxed);
            RESTORE_FLAG[slot].store(true, Ordering::Relaxed);
        }
    }
}

#[skyline::hook(replace = GetNpadStates)]
unsafe fn pad_hook(
    out_states: *mut NpadHandheldState,
    count: i32,
    id: &NpadId,
) -> i32 {
    let res = original!()(out_states, count, id);

    if res > 0 && !out_states.is_null() {
        let p = match *id {
            NpadId::No1 => 0,
            NpadId::No2 => 1,
            NpadId::No3 => 2,
            NpadId::No4 => 3,
            NpadId::No5 => 4,
            NpadId::No6 => 5,
            NpadId::No7 => 6,
            NpadId::No8 => 7,
            _ => return res,
        };

        let st = &mut *out_states;
        let now = st.Buttons;
        let edge = now & !LAST_PAD[p];
        LAST_PAD[p] = now;

        if IN_BATTLE.swap(false, Ordering::Relaxed) {
            return res;
        }

        if RESTORE_FLAG[p].load(Ordering::Relaxed) {
            let saved = LAST_SKIN[p].load(Ordering::Relaxed);
            if saved != 255 && saved > 0 {
                R_QUEUE[p].store(saved * 2 + 20, Ordering::Relaxed);
            }
            RESTORE_FLAG[p].store(false, Ordering::Relaxed);
        }

        let jump_btn = NpadButton::ZR.bits() | NpadButton::ZL.bits();
        if (edge & jump_btn) != 0 {
            let q = R_QUEUE[p].load(Ordering::Relaxed);
            R_QUEUE[p].store(q.saturating_add(16), Ordering::Relaxed);
        }

        let rem = R_QUEUE[p].load(Ordering::Relaxed);
        if rem > 0 {
            let saved = LAST_SKIN[p].load(Ordering::Relaxed);
            let pulses = if saved != 255 { saved * 2 } else { rem };
            if rem <= pulses && rem % 2 == 0 {
                st.Buttons |= NpadButton::R.bits();
            } else {
                st.Buttons &= !NpadButton::R.bits();
            }
            R_QUEUE[p].store(rem - 1, Ordering::Relaxed);
        }
    }

    res
}

#[skyline::main(name = "css_color_helper")]
pub fn main() {
    Agent::new("fighter")
        .on_line(Main, record_skin)
        .install();
    skyline::install_hook!(pad_hook);
}
