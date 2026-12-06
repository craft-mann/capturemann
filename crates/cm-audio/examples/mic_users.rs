//! Prints who uses the microphone now (VOC-5). Reads no sound.
fn main() {
    println!("support: {:?}", cm_audio::meeting_notice_support());
    match cm_audio::mic_users() {
        Ok(users) => {
            for u in &users {
                println!("{:?} -> {:?}", u.ids, cm_audio::meeting::classify(u));
            }
            println!("{} program(s)", users.len());
        }
        Err(e) => println!("{e}"),
    }
}
