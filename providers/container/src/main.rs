use learning_lab::{Container, Result, Scenario};
use std::{
    env, fs,
    io::{self, IsTerminal},
};
use uuid::Uuid;
fn main() -> Result<()> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    match args.as_slice() {
        [verb, path, ttl, seed @ ..] if verb == "launch" && seed.len() <= 1 => {
            let scenario = Scenario::load(&fs::read_to_string(path)?)?;
            let attempt = match seed.first() {
                Some(seed) => Uuid::parse_str(seed)?,
                None => Uuid::new_v4(),
            };
            let lab = Container::provision(&scenario, attempt, ttl.parse()?)?;
            eprintln!("{}\n{}", scenario.title, scenario.instructions);
            println!("{}", lab.id);
        }
        [verb, id] if verb == "connect" => {
            Container { id: id.parse()? }.terminal(io::stdin().is_terminal())?;
        }
        [verb, id, path] if verb == "assess" => {
            let scenario = Scenario::load(&fs::read_to_string(path)?)?;
            let result = Container { id: id.parse()? }.assess(&scenario)?;
            println!("{}", serde_json::to_string(&result)?);
        }
        [verb, id] if verb == "destroy" => Container { id: id.parse()? }.destroy()?,
        _ => {
            return Err("usage: learning-lab launch SCENARIO TTL [ATTEMPT_UUID] | connect ID | assess ID SCENARIO | destroy ID".into());
        }
    }
    Ok(())
}
