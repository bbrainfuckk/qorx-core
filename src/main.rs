// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

use std::env;
use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

const VERSION: &str = "1.0.1";
const MAX_FRAME: usize = 1_048_576;

#[derive(Debug)]
struct Options {
    kernel: PathBuf,
    root: PathBuf,
    llm_program: Option<PathBuf>,
    llm_args: Vec<String>,
    query: String,
}

struct KernelProcess {
    child: Child,
    input: ChildStdin,
    output: ChildStdout,
}

impl KernelProcess {
    fn start(kernel: &Path, root: &Path) -> io::Result<Self> {
        let kernel = local_file(kernel, "kernel")?;
        let root = root.canonicalize()?;
        if !root.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "source root is not a directory",
            ));
        }
        let mut child = Command::new(kernel)
            .arg("serve")
            .arg(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()?;
        let input = child
            .stdin
            .take()
            .ok_or_else(|| io::Error::other("kernel stdin unavailable"))?;
        let output = child
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("kernel stdout unavailable"))?;
        Ok(Self {
            child,
            input,
            output,
        })
    }

    fn query(&mut self, query: &str) -> io::Result<String> {
        write_frame(&mut self.input, query.as_bytes())?;
        let bytes = read_frame(&mut self.output)?;
        String::from_utf8(bytes)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "kernel returned non-UTF-8"))
    }
}

impl Drop for KernelProcess {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn sibling_kernel() -> PathBuf {
    let name = if cfg!(windows) {
        "qorx-kernel.exe"
    } else {
        "qorx-kernel"
    };
    env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(|parent| parent.join(name)))
        .unwrap_or_else(|| PathBuf::from(name))
}

fn parse_options(args: &[String], command: &str) -> Result<Options, String> {
    let mut options = Options {
        kernel: sibling_kernel(),
        root: env::current_dir().map_err(|error| error.to_string())?,
        llm_program: None,
        llm_args: Vec::new(),
        query: String::new(),
    };
    let mut query = Vec::new();
    let mut index = 2;
    while index < args.len() {
        match args[index].as_str() {
            "--kernel" => {
                index += 1;
                options.kernel = PathBuf::from(value(args, index, "--kernel")?);
            }
            "--root" => {
                index += 1;
                options.root = PathBuf::from(value(args, index, "--root")?);
            }
            "--llm-program" => {
                index += 1;
                options.llm_program = Some(PathBuf::from(value(args, index, "--llm-program")?));
            }
            "--llm-arg" => {
                index += 1;
                options
                    .llm_args
                    .push(value(args, index, "--llm-arg")?.to_owned());
            }
            "--" => {
                query.extend_from_slice(&args[index + 1..]);
                break;
            }
            argument if argument.starts_with('-') => {
                return Err(format!("unknown option: {argument}"));
            }
            argument => query.push(argument.to_owned()),
        }
        index += 1;
    }
    options.query = query.join(" ");
    if command == "ask" && options.query.trim().is_empty() {
        return Err("ask requires a query".into());
    }
    Ok(options)
}

fn value<'a>(args: &'a [String], index: usize, option: &str) -> Result<&'a str, String> {
    args.get(index)
        .map(String::as_str)
        .ok_or_else(|| format!("{option} requires a value"))
}

fn local_file(path: &Path, label: &str) -> io::Result<PathBuf> {
    if path.to_string_lossy().contains("://") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{label} must be a local file, not a URL"),
        ));
    }
    let path = path.canonicalize()?;
    if !path.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{label} is not a file"),
        ));
    }
    Ok(path)
}

fn write_frame(writer: &mut impl Write, bytes: &[u8]) -> io::Result<()> {
    if bytes.len() > MAX_FRAME {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "query is too large",
        ));
    }
    writer.write_all(&(bytes.len() as u32).to_le_bytes())?;
    writer.write_all(bytes)?;
    writer.flush()
}

fn read_frame(reader: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut length = [0_u8; 4];
    reader.read_exact(&mut length)?;
    let length = u32::from_le_bytes(length) as usize;
    if length > MAX_FRAME {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "kernel frame is too large",
        ));
    }
    let mut bytes = vec![0; length];
    reader.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn proof_value<'a>(proof: &'a str, key: &str) -> Option<&'a str> {
    proof.lines().find_map(|line| line.strip_prefix(key))
}

fn make_prompt(query: &str, proof: &str) -> String {
    format!(
        "Answer only from the Qorx proof below. Every non-empty answer line must contain at least one matching citation such as [Q1]. Never invent a citation. If the proof refuses or does not support the answer, output exactly QORX_REFUSAL.\n\nQuestion:\n{query}\n\n{proof}"
    )
}

fn run_local_model(program: &Path, args: &[String], prompt: &str) -> io::Result<String> {
    let program = local_file(program, "local model")?;
    let mut command = Command::new(program);
    let mut prompt_in_argument = false;
    for argument in args {
        if argument.contains("{prompt}") {
            command.arg(argument.replace("{prompt}", prompt));
            prompt_in_argument = true;
        } else {
            command.arg(argument);
        }
    }
    command
        .stdin(if prompt_in_argument {
            Stdio::null()
        } else {
            Stdio::piped()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());
    let mut child = command.spawn()?;
    if !prompt_in_argument {
        child
            .stdin
            .take()
            .ok_or_else(|| io::Error::other("local model stdin unavailable"))?
            .write_all(prompt.as_bytes())?;
    }
    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "local model exited with {}",
            output.status
        )));
    }
    String::from_utf8(output.stdout)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "local model returned non-UTF-8"))
}

fn citation_gate(answer: &str, evidence_count: usize) -> bool {
    let answer = answer.trim();
    if answer == "QORX_REFUSAL" {
        return true;
    }
    if answer.is_empty() || evidence_count == 0 {
        return false;
    }
    answer
        .lines()
        .filter(|line| !line.trim().is_empty())
        .all(|line| {
            (1..=evidence_count).any(|number| line.contains(&format!("[Q{number}]")))
                && !contains_unknown_citation(line, evidence_count)
        })
}

fn contains_unknown_citation(line: &str, evidence_count: usize) -> bool {
    let mut rest = line;
    while let Some(start) = rest.find("[Q") {
        rest = &rest[start + 2..];
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 || rest.as_bytes().get(digits) != Some(&b']') {
            return true;
        }
        let number = rest[..digits].parse::<usize>().unwrap_or(usize::MAX);
        if number == 0 || number > evidence_count {
            return true;
        }
        rest = &rest[digits + 1..];
    }
    false
}

fn answer_query(kernel: &mut KernelProcess, options: &Options, query: &str) -> io::Result<()> {
    let proof = kernel.query(query)?;
    if proof_value(&proof, "status=") != Some("answerable") || options.llm_program.is_none() {
        println!("{proof}");
        return Ok(());
    }

    let evidence_count = proof_value(&proof, "evidence_count=")
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    let prompt = make_prompt(query, &proof);
    let draft = run_local_model(
        options.llm_program.as_deref().expect("checked above"),
        &options.llm_args,
        &prompt,
    )?;
    if citation_gate(&draft, evidence_count) {
        println!("{}\n\n--- Qorx proof ---\n{proof}", draft.trim());
    } else {
        println!(
            "QORX_REFUSAL\nreason=local_model_output_failed_citation_gate\n\n--- Qorx proof ---\n{proof}"
        );
    }
    Ok(())
}

fn ask(options: Options) -> io::Result<()> {
    let mut kernel = KernelProcess::start(&options.kernel, &options.root)?;
    let query = options.query.clone();
    answer_query(&mut kernel, &options, &query)
}

fn shell(options: Options) -> io::Result<()> {
    let mut kernel = KernelProcess::start(&options.kernel, &options.root)?;
    let stdin = io::stdin();
    let mut input = stdin.lock();
    let mut line = String::new();
    loop {
        eprint!("qorx> ");
        io::stderr().flush()?;
        line.clear();
        if input.read_line(&mut line)? == 0 {
            break;
        }
        let query = line.trim();
        if query.eq_ignore_ascii_case("exit") || query.eq_ignore_ascii_case("quit") {
            break;
        }
        if !query.is_empty() {
            answer_query(&mut kernel, &options, query)?;
        }
    }
    Ok(())
}

fn self_test() {
    assert!(citation_gate("Water freezes at zero Celsius. [Q1]", 2));
    assert!(!citation_gate("Water freezes at zero Celsius.", 2));
    assert!(!citation_gate("Unsupported. [Q3]", 2));
    assert!(citation_gate("QORX_REFUSAL", 0));
    assert!(local_file(Path::new("https://example.com/model"), "model").is_err());
    println!("qorx self-test passed");
}

fn usage() {
    eprintln!(
        "Qorx Core {VERSION}\n\
         usage:\n  qorx ask [--kernel PATH] [--root DIR] [--llm-program PATH] [--llm-arg ARG] -- QUERY\n  qorx shell [--kernel PATH] [--root DIR] [--llm-program PATH] [--llm-arg ARG]\n  qorx self-test"
    );
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("ask") => ask(parse_options(&args, "ask")?).map_err(|error| error.to_string()),
        Some("shell") => shell(parse_options(&args, "shell")?).map_err(|error| error.to_string()),
        Some("self-test") => {
            self_test();
            Ok(())
        }
        Some("--version" | "-V") => {
            println!("qorx {VERSION}");
            Ok(())
        }
        _ => {
            usage();
            Err("invalid arguments".into())
        }
    }
}

fn main() {
    if let Err(error) = run() {
        eprintln!("qorx: {error}");
        std::process::exit(2);
    }
}
