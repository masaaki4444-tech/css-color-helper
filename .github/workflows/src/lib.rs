#![feature(proc_macro_hygiene)]

use std::sync::atomic::{AtomicU8, AtomicBool, Ordering};
use smash::app::{self, lua_bind::*};
use smash::lib::lua_const::*;
use smashline::*;
use ninput::{NpadButton, NpadId};

static SAVED_COLORS: [AtomicU8; 8] = [
    AtomicU8::new(255), AtomicU8::new(255), AtomicU8::new(255), AtomicU8::new(255),
    AtomicU8::new(255), AtomicU8::new(255), AtomicU8::new(255), AtomicU8::new(255),
];

static NEEDS_RESTORE: [AtomicBool; 8] = [
    AtomicBool::new(false), AtomicBool::new(false), AtomicBool::new(false), AtomicBool::new(false),
    AtomicBool::new(false), AtomicBool::new(false), AtomicBool::new(false), AtomicBool::new(false),
];

static AUTO_R_PULSES: [AtomicU8; 8] = [
    AtomicU8::new(0), AtomicU8::new(0), AtomicU8::new(0), AtomicU8::new(0),
    AtomicU8::new(0), AtomicU8::new(0), AtomicU8::new(0), AtomicU8::new(0),
];
static AUTO_L_PULSES: [AtomicU8; 8] = [
    AtomicU8::new(0), AtomicU8::new(0), AtomicU8::new(0), AtomicU8::new(0),
    AtomicU8::new(0), AtomicU8::new(0), AtomicU8::new(0), AtomicU8::new(0),
];

static mut PREV_BUTTONS: [u64; 8] = [0; 8];

#[fighter_frame_callback]
fn save_fighter_color_callback(fighter: &mut L2CFighterCommon) {
    unsafe {
        let entry_id = WorkModule::get_int(
            fighter.module_accessor,
            *FIGHTER_INSTANCE_WORK_ID_INT_ENTRY_ID,
        ) as usize;

        if entry_id < 8 {
            let color_id = WorkModule::get_int(
                fighter.module_accessor,
                *FIGHTER_INSTANCE_WORK_ID_INT_COLOR,
            ) as u8;

            SAVED_COLORS[entry_id].store(color_id, Ordering::Relaxed);
            NEEDS_RESTORE[entry_id].store(true, Ordering::Relaxed);
        }
    }
}

#[skyline::hook(replace = ninput::nn_hid_get_npad_states)]
unsafe fn handle_npad_states(
    out_states: *mut ninput::NpadHandheldState,
    count: i32,
    id: &NpadId,
) -> i32 {
    let ret = original!()(out_states, count, id);

    if ret > 0 && !out_states.is_null() {
        let port = match id {
            NpadId::No1 => 0,
            NpadId::No2 => 1,
            NpadId::No3 => 2,
            NpadId::No4 => 3,
            NpadId::No5 => 4,
            NpadId::No6 => 5,
            NpadId::No7 => 6,
            NpadId::No8 => 7,
            _ => return ret,
        };

        let state = &mut *out_states;
        let current = state.buttons;
        let just_pressed = current & !PREV_BUTTONS[port];
        PREV_BUTTONS[port] = current;

        if !app::sv_system::fight_manager().is_null() {
            return ret;
        }

        if NEEDS_RESTORE[port].load(Ordering::Relaxed) {
            let target = SAVED_COLORS[port].load(Ordering::Relaxed);
            if target != 255 && target > 0 {
                AUTO_R_PULSES[port].store(target * 2 + 20, Ordering::Relaxed);
            }
            NEEDS_RESTORE[port].store(false, Ordering::Relaxed);
        }

        if (just_pressed & NpadButton::ZR.bits()) != 0 {
            let cur = AUTO_R_PULSES[port].load(Ordering::Relaxed);
            AUTO_R_PULSES[port].store(cur.saturating_add(16), Ordering::Relaxed);
        }

        if (just_pressed & NpadButton::ZL.bits()) != 0 {
            let cur = AUTO_L_PULSES[port].load(Ordering::Relaxed);
            AUTO_L_PULSES[port].store(cur.saturating_add(16), Ordering::Relaxed);
        }

        let r_rem = AUTO_R_PULSES[port].load(Ordering::Relaxed);
        if r_rem > 0 {
            let target = SAVED_COLORS[port].load(Ordering::Relaxed);
            let active_pulses = if target != 255 { target * 2 } else { r_rem };
            if r_rem <= active_pulses && r_rem % 2 == 0 {
                state.buttons |= NpadButton::R.bits();
            } else {
                state.buttons &= !NpadButton::R.bits();
            }
            AUTO_R_PULSES[port].store(r_rem - 1, Ordering::Relaxed);
        }

        let l_rem = AUTO_L_PULSES[port].load(Ordering::Relaxed);
        if l_rem > 0 {
            if l_rem % 2 == 0 {
                state.buttons |= NpadButton::L.bits();
            } else {
                state.buttons &= !NpadButton::L.bits();
            }
            AUTO_L_PULSES[port].store(l_rem - 1, Ordering::Relaxed);
        }
    }

    ret
}

#[skyline::main(name = "css_color_helper")]
pub fn main() {
    println!("[css_color_helper] Loaded for SSBU 13.0.5!");
    install_agent_frame_callbacks!(save_fighter_color_callback);
    skyline::install_hook!(handle_npad_states);
}
