#![no_main]

use arbitrary::Arbitrary;
use lemonfiber_door::kept::{Kept, Sought, MOST};
use libfuzzer_sys::fuzz_target;

const KEY: &str = "00112233445566778899aabbccddeeff";
const KEY_SHA256: &str = "5947d7c33d783f94b3b4c1a96ebc8991ed28f1b069b71e03376cba8caa98a720";

#[derive(Debug, Arbitrary)]
struct Input<'a> {
    before: &'a [u8],
    after: &'a [u8],
    encoded: u32,
    carried: bool,
}

fuzz_target!(|input: Input<'_>| {
    let Ok(kept) = Kept::of(&[KEY_SHA256.to_owned()], "^[0-9a-f]{32}$") else {
        unreachable!("the key is one a door keeps out");
    };
    let mut part = input.before.to_vec();
    if input.carried {
        for (at, byte) in KEY.bytes().enumerate() {
            if input.encoded >> at & 1 == 1 {
                part.extend(format!("%{byte:02x}").bytes());
            } else {
                part.push(byte);
            }
        }
    }
    part.extend(input.after);
    let sought = kept.sought(&[&part]);
    if part.len() > MOST {
        assert_eq!(sought, Sought::Beyond);
    } else if input.carried && !input.before.contains(&b'%') {
        assert_ne!(sought, Sought::Clear);
    }
});
