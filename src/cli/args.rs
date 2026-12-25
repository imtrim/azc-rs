use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};
use clap_complete::Shell;

use crate::config::Site;

const LONG_VERSION: &str = concat!(
    env!("AZC_VERSION"),
    "\ncommit ",
    env!("AZC_COMMIT"),
    "\ndate   ",
    env!("AZC_COMMIT_DATE"),
    "\ntarget ",
    env!("AZC_TARGET")
);

const SERVICE: &str = "Service name or ID";

#[derive(Parser)]
#[command(
    name = "azc",
    version = crate::version::VERSION,
    long_version = LONG_VERSION,
    about = "Terminal dashboard and CLI for Aéza (aeza.net and aeza.ru)",
    long_about = "azc manages Aéza servers, domains and billing. Run it without a command to open the \
                  dashboard, or use the commands below in a shell or a script."
)]
pub struct Cli {
    #[arg(long, short, global = true, help = "Config profile (default: the active one)")]
    pub profile: Option<String>,
    #[arg(
        long,
        env = "AEZA_API_KEY",
        global = true,
        hide_env_values = true,
        help = "API key (not saved to the config)"
    )]
    pub api_key: Option<String>,
    #[arg(
        long,
        env = "AEZA_SITE",
        global = true,
        hide_env_values = true,
        value_enum,
        help = "Aéza site of the account (default: the profile's one)"
    )]
    pub site: Option<Site>,
    #[arg(long, global = true, help = "Print JSON instead of tables")]
    pub json: bool,
    #[arg(long, short, global = true, help = "Answer yes to every confirmation, for scripts")]
    pub yes: bool,
    #[cfg(feature = "demo")]
    #[arg(long, env = "AZC_DEMO", help = "Open the dashboard on a made-up account, without a key and network")]
    pub demo: bool,
    #[command(subcommand)]
    pub cmd: Option<Cmd>,
}

#[derive(Subcommand)]
pub enum Cmd {
    #[command(about = "Open the interactive dashboard (default)")]
    Tui,
    #[command(subcommand, about = "Manage API keys and profiles")]
    Auth(AuthCmd),
    #[command(about = "List services")]
    Services,
    #[command(subcommand, about = "Show and control one service")]
    Service(ServiceCmd),
    #[command(subcommand, about = "Backups of a server")]
    Backup(BackupCmd),
    #[command(subcommand, about = "IP addresses and PTR records of a server")]
    Ip(IpCmd),
    #[command(subcommand, about = "Domains: DNS hosting and nameservers")]
    Domain(DomainCmd),
    #[command(subcommand, about = "DNS records of a domain")]
    Dns(DnsCmd),
    #[command(subcommand, name = "ssh-key", about = "SSH keys of the account")]
    SshKey(SshKeyCmd),
    #[command(about = "List operating systems and recipes for reinstalling")]
    Os,
    #[command(about = "Show the account balance")]
    Balance,
    #[command(about = "List recent transactions")]
    Transactions {
        #[arg(long, default_value_t = 20, help = "How many to show")]
        limit: usize,
    },
    #[command(about = "Check for a newer version and print the command to install it")]
    Update,
    #[command(about = "Print shell completions: bash, zsh, fish, powershell or elvish")]
    Completions {
        #[arg(value_enum)]
        shell: Shell,
    },
    #[command(about = "Print the manual page (man 1 azc)")]
    Man,
}

#[derive(Subcommand)]
pub enum AuthCmd {
    #[command(about = "Save an API key to a profile (prompts for the key)")]
    Login,
    #[command(about = "Show profiles and check the active key")]
    Status,
    #[command(about = "Remove a profile from the config")]
    Logout,
}

#[derive(Subcommand)]
pub enum ServiceCmd {
    #[command(about = "Show the details of a service")]
    Show {
        #[arg(help = SERVICE)]
        service: String,
    },
    #[command(about = "Power a server on")]
    Start {
        #[arg(help = SERVICE)]
        service: String,
    },
    #[command(about = "Restart a server")]
    Restart {
        #[arg(help = SERVICE)]
        service: String,
        #[arg(long, help = "Hard reset, like pressing the reset button")]
        force: bool,
    },
    #[command(about = "Power a server off")]
    Stop {
        #[arg(help = SERVICE)]
        service: String,
        #[arg(long, help = "Cut the power instead of shutting down")]
        force: bool,
    },
    #[command(about = "Boot a server into rescue mode, or back from it")]
    Rescue {
        #[arg(help = SERVICE)]
        service: String,
        #[arg(long, help = "Leave rescue mode and boot from the disk")]
        leave: bool,
    },
    #[command(about = "Print the VNC address and password")]
    Vnc {
        #[arg(help = SERVICE)]
        service: String,
    },
    #[command(about = "Set a new root password and print it")]
    Password {
        #[arg(help = SERVICE)]
        service: String,
        #[arg(long, help = "Read the password from stdin instead of generating one")]
        password_stdin: bool,
    },
    #[command(about = "Reinstall the operating system, destroying all data")]
    Reinstall {
        #[arg(help = SERVICE)]
        service: String,
        #[arg(long, help = "Operating system, see `azc os`")]
        os: String,
        #[arg(long, help = "Recipe to run after the install, see `azc os`")]
        recipe: Option<String>,
        #[arg(long = "ssh-key", value_name = "KEY", help = "SSH key name or ID to add, can repeat")]
        ssh_keys: Vec<String>,
        #[arg(long, help = "Read the root password from stdin instead of generating one")]
        password_stdin: bool,
    },
    #[command(about = "Renew a service from the balance")]
    Renew {
        #[arg(help = SERVICE)]
        service: String,
        #[arg(long, help = "Payment term, such as month or year (default: the current one)")]
        term: Option<String>,
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..=100), help = "Number of terms")]
        count: u32,
    },
    #[command(about = "Turn auto-renewal on or off")]
    AutoRenew {
        #[arg(help = SERVICE)]
        service: String,
        #[arg(value_enum)]
        state: OnOff,
    },
    #[command(about = "Delete a service and all its data")]
    Delete {
        #[arg(help = SERVICE)]
        service: String,
    },
}

#[derive(Subcommand)]
pub enum BackupCmd {
    #[command(about = "List backups")]
    List {
        #[arg(help = SERVICE)]
        service: String,
    },
    #[command(about = "Make a backup now")]
    Create {
        #[arg(help = SERVICE)]
        service: String,
        #[arg(long, help = "Backup name (default: manual-DATE-TIME)")]
        name: Option<String>,
    },
    #[command(about = "Replace the disk with a backup")]
    Restore {
        #[arg(help = SERVICE)]
        service: String,
        #[arg(help = "Backup name or ID")]
        backup: String,
    },
    #[command(about = "Delete a backup")]
    Delete {
        #[arg(help = SERVICE)]
        service: String,
        #[arg(help = "Backup name or ID")]
        backup: String,
    },
    #[command(about = "Turn paid automatic backups on")]
    Enable {
        #[arg(help = SERVICE)]
        service: String,
    },
    #[command(about = "Turn automatic backups off")]
    Disable {
        #[arg(help = SERVICE)]
        service: String,
    },
    #[command(about = "Show or change the backup schedule")]
    Schedule {
        #[arg(help = SERVICE)]
        service: String,
        #[command(flatten)]
        set: ScheduleArgs,
    },
}

#[derive(Args)]
pub struct ScheduleArgs {
    #[arg(long, value_enum, help = "How often to make a backup")]
    pub every: Option<Every>,
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..=5), help = "How many backups to keep, 1–5")]
    pub keep: Option<u32>,
    #[arg(long, help = "Week day (monday…sunday) or month day (1–30)")]
    pub day: Option<String>,
    #[arg(long, conflicts_with_all = ["every", "keep", "day"], help = "Remove the schedule")]
    pub off: bool,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Every {
    Day,
    Week,
    Month,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum OnOff {
    On,
    Off,
}

#[derive(Subcommand)]
pub enum IpCmd {
    #[command(about = "List IPv4 and IPv6 addresses")]
    List {
        #[arg(help = SERVICE)]
        service: String,
    },
    #[command(about = "Set the PTR record (reverse DNS) of an IPv4 address")]
    Ptr {
        #[arg(help = SERVICE)]
        service: String,
        ip: String,
        #[arg(help = "Host name, such as mail.example.com")]
        domain: String,
    },
    #[command(about = "Make an IPv4 address the main one")]
    Main {
        #[arg(help = SERVICE)]
        service: String,
        ip: String,
    },
}

#[derive(Subcommand)]
pub enum DomainCmd {
    #[command(about = "List domains in DNS hosting")]
    List,
    #[command(about = "Add a domain to DNS hosting")]
    Add {
        #[arg(help = "Domain, such as example.com")]
        name: String,
    },
    #[command(about = "Remove a domain and all its DNS records")]
    Delete {
        #[arg(help = "Domain name or ID")]
        domain: String,
    },
    #[command(about = "Check the TXT record that proves ownership")]
    Verify {
        #[arg(help = "Domain name or ID")]
        domain: String,
    },
    #[command(about = "Check that the domain points to Aéza nameservers")]
    Delegation {
        #[arg(help = "Domain name or ID")]
        domain: String,
    },
    #[command(about = "Change the nameservers of a domain bought through Aéza")]
    Ns {
        #[arg(help = "Domain service name or ID")]
        domain: String,
        #[arg(required = true, num_args = 1..=4, help = "Up to four nameservers")]
        servers: Vec<String>,
    },
}

#[derive(Subcommand)]
pub enum DnsCmd {
    #[command(about = "List DNS records")]
    List {
        #[arg(help = "Domain name or ID")]
        domain: String,
    },
    #[command(about = "Add a DNS record")]
    Add {
        #[arg(help = "Domain name or ID")]
        domain: String,
        #[arg(value_name = "TYPE", help = "A, AAAA, CNAME, MX, TXT, SRV…")]
        kind: String,
        #[arg(help = "Record name, @ for the domain itself")]
        name: String,
        content: String,
        #[command(flatten)]
        opts: RecordOpts,
        #[arg(long, help = "Add the record turned off")]
        disabled: bool,
    },
    #[command(about = "Change a DNS record; options not given stay as they are")]
    Set {
        #[arg(help = "Domain name or ID")]
        domain: String,
        #[arg(help = "Record ID, see `azc dns list`")]
        record: i64,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        content: Option<String>,
        #[command(flatten)]
        opts: RecordOpts,
        #[arg(long, conflicts_with = "disable", help = "Turn the record on")]
        enable: bool,
        #[arg(long, help = "Turn the record off")]
        disable: bool,
    },
    #[command(about = "Delete a DNS record")]
    Delete {
        #[arg(help = "Domain name or ID")]
        domain: String,
        #[arg(help = "Record ID, see `azc dns list`")]
        record: i64,
    },
}

#[derive(Args)]
pub struct RecordOpts {
    #[arg(long, help = "Time to live, seconds")]
    pub ttl: Option<i64>,
    #[arg(long, help = "Priority (MX, SRV)")]
    pub priority: Option<i64>,
    #[arg(long, help = "Weight (SRV)")]
    pub weight: Option<i64>,
    #[arg(long, help = "Port (SRV)")]
    pub port: Option<i64>,
    #[arg(long, help = "Note for yourself")]
    pub note: Option<String>,
}

#[derive(Subcommand)]
pub enum SshKeyCmd {
    #[command(about = "List SSH keys")]
    List,
    #[command(about = "Upload a public key")]
    Add {
        name: String,
        #[arg(value_name = "FILE", help = "Public key file, or - for stdin")]
        file: PathBuf,
        #[arg(long, help = "Add it to new servers by default")]
        auto: bool,
    },
    #[command(about = "Delete an SSH key")]
    Delete {
        #[arg(help = "Key name or ID")]
        key: String,
    },
}
