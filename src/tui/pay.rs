use std::{
    future::Future,
    time::{Duration, Instant},
};

use serde_json::{Map, Value, json};

use super::{
    actions::{self, Action, After, FormKind, Op, OpOut},
    app::{App, Confirm, Info, InfoRow, Level, Menu, Msg, Overlay, Res, Section, Source, Wait},
    forms::{Field, Form},
};
use crate::{
    api::{
        self, Client,
        billing::{
            Autopay, CARD, Catalog, ChangePrice, Invoice, IpPrice, OrderPrice, PayMethod, Plan, Resource,
            ResourcesPrice, SBP, WithdrawMethod, to_minor,
        },
        models::{Choice, Service},
    },
    util::{self, money, term_label},
};

const SERVER_TYPES: [&str; 4] = ["vps", "hicpu", "storage", "dedicated"];
const ORDER_TYPES: [(&str, &str); 6] = [
    ("vps", "Virtual servers"),
    ("hicpu", "High-CPU servers"),
    ("dedicated", "Dedicated servers"),
    ("storage", "Storage servers"),
    ("vhost", "Web hosting"),
    ("soft", "ISPmanager license"),
];
const AUTOPAY_MIN: i64 = 10_000;
const POLL_EVERY: Duration = Duration::from_secs(10);
const POLL_FOR: Duration = Duration::from_secs(3600);

#[derive(Debug, Clone)]
pub enum PayAction {
    Order,
    OrderType(&'static str),
    OrderGroup(&'static str, i64),
    OrderPlan(i64),
    ChangePlan(i64),
    ChangePlanTo { id: i64, plan: i64, name: String, price: ChangePrice },
    AddResources(i64),
    BuyIp(i64),
    ReplaceIp { id: i64, key: String },
    FinanceMenu,
    TopUp(Option<i64>),
    Autopay,
    AutopaySetup,
    AutopayOff,
    LinkMethod(&'static str),
    UnlinkMethod { id: String, name: String },
    ReferralMenu,
    Withdraw,
}

#[derive(Debug, Clone)]
pub enum PayForm {
    Order(Box<Plan>),
    Resources(i64, Vec<Resource>),
    BuyIp(i64, IpPrice),
    TopUp(Vec<PayMethod>),
    Autopay,
    Withdraw(Vec<WithdrawMethod>),
}

#[derive(Debug, Clone)]
pub enum PayOp {
    Order(Value),
    ChangePlan { id: i64, plan: i64 },
    AddResources { id: i64, values: Value },
    BuyIp { id: i64, domain: String },
    ReplaceIp { id: i64, key: String },
    TopUp { method: String, amount: i64 },
    Autopay { exists: bool, consent: bool, method: String, threshold: i64, amount: i64 },
    AutopayOff,
    LinkMethod { slug: &'static str, consent: bool },
    UnlinkMethod { id: String, autopay_off: bool },
    Withdraw { method: Option<i64>, wallet: String, amount: i64 },
}

#[derive(Debug, Clone)]
pub struct Draft {
    pub plan: Box<Plan>,
    pub term: String,
    pub count: i64,
    pub backups: bool,
    pub lines: Vec<String>,
    pub body: Value,
}

#[allow(clippy::large_enum_variant)]
pub enum Step {
    Catalog(Catalog),
    OrderOptions { plan: i64, os: Vec<Choice>, recipes: Vec<Choice> },
    OrderPrice(Draft, OrderPrice),
    Upgrades { id: i64, plans: Vec<(Plan, ChangePrice)>, refused: Vec<String> },
    Resources(i64, Vec<Resource>),
    ResourcesPrice { id: i64, values: Value, lines: Vec<String>, price: ResourcesPrice },
    BuyIp(i64, IpPrice),
    ReplaceIp { id: i64, key: String, price: IpPrice },
    TopUp(Vec<PayMethod>, Option<i64>),
    Autopay(Autopay),
    AutopaySetup(Autopay),
    Withdraw(Vec<WithdrawMethod>),
}

pub struct InvoiceWatch {
    pub id: i64,
    pub next: Instant,
    pub until: Instant,
}

impl PayOp {
    pub const fn label(&self) -> &'static str {
        match self {
            Self::Order(_) => "Order",
            Self::ChangePlan { .. } => "Plan change",
            Self::AddResources { .. } => "Extra resources",
            Self::BuyIp { .. } => "New IPv4",
            Self::ReplaceIp { .. } => "IPv4 replacement",
            Self::TopUp { .. } => "Top-up invoice",
            Self::Autopay { .. } => "Auto top-up",
            Self::AutopayOff => "Auto top-up off",
            Self::LinkMethod { .. } => "Payment method",
            Self::UnlinkMethod { .. } => "Payment method removal",
            Self::Withdraw { .. } => "Withdrawal",
        }
    }

    pub const fn after(&self) -> After {
        match self {
            Self::Order(_) => After::Paid(None),
            Self::ChangePlan { id, .. }
            | Self::AddResources { id, .. }
            | Self::BuyIp { id, .. }
            | Self::ReplaceIp { id, .. } => After::Paid(Some(*id)),
            Self::TopUp { .. } => After::List(Source::Transactions),
            Self::Autopay { .. } | Self::AutopayOff | Self::LinkMethod { .. } | Self::UnlinkMethod { .. } => {
                After::List(Source::Autopay)
            }
            Self::Withdraw { .. } => After::Withdrawn,
        }
    }

    pub const fn moves_money(&self) -> bool {
        matches!(
            self,
            Self::Order(_)
                | Self::ChangePlan { .. }
                | Self::AddResources { .. }
                | Self::BuyIp { .. }
                | Self::ReplaceIp { .. }
                | Self::Autopay { .. }
                | Self::LinkMethod { .. }
                | Self::Withdraw { .. }
        )
    }

    pub async fn run(self, c: Client) -> api::Result<OpOut> {
        let status = match self {
            Self::Order(body) => c.order(body).await?,
            Self::ChangePlan { id, plan } => c.change_plan(id, plan).await?,
            Self::AddResources { id, values } => c.add_resources(id, &values).await?,
            Self::BuyIp { id, domain } => c.buy_ip(id, &domain).await?,
            Self::ReplaceIp { id, key } => c.replace_ip(id, &key).await?,
            Self::TopUp { method, amount } => return Ok(invoice_info(c.create_invoice(&method, amount).await?)),
            Self::Autopay { exists, consent, method, threshold, amount } => {
                if consent {
                    c.accept_recurrent_terms().await?;
                }
                c.set_autopay(exists, &method, threshold, amount).await?;
                return Ok(OpOut::Done);
            }
            Self::AutopayOff => {
                c.disable_autopay().await?;
                return Ok(OpOut::Done);
            }
            Self::LinkMethod { slug, consent } => {
                if consent {
                    c.accept_recurrent_terms().await?;
                }
                return Ok(match c.link_method(slug).await? {
                    Some(link) => OpOut::Info(
                        Info::new("Confirm the payment method", vec![InfoRow::sensitive("Link", link.clone())])
                            .note("Finish on that page, then press r here")
                            .link(link),
                    ),
                    None => OpOut::Done,
                });
            }
            Self::UnlinkMethod { id, autopay_off } => {
                if autopay_off {
                    c.disable_autopay().await?;
                }
                c.unlink_method(&id).await?;
                return Ok(OpOut::Done);
            }
            Self::Withdraw { method, wallet, amount } => {
                c.withdraw(method, &wallet, amount).await?;
                return Ok(OpOut::Done);
            }
        };
        Ok(actions::paid(status))
    }
}

fn invoice_info(i: Invoice) -> OpOut {
    let mut rows = Vec::new();
    if let Some(l) = &i.link {
        rows.push(InfoRow::sensitive("Pay here", l.clone()));
    }
    if let Some(a) = &i.address {
        rows.push(InfoRow::sensitive("Address", a.clone()));
    }
    if let Some(s) = &i.send {
        rows.push(InfoRow::new("Send exactly", s.clone()));
    }
    if let Some(l) = &i.file {
        rows.push(InfoRow::sensitive("Invoice file", l.clone()));
    }
    if rows.is_empty() {
        return if i.status == "performed" {
            OpOut::Done
        } else {
            OpOut::Warn(format!("invoice #{} is created, but came without a payment link: see the Aéza website", i.id))
        };
    }
    let mut info = Info::new(format!("Invoice #{}", i.id), rows).note("azc checks the payment itself and tells you");
    info.qr = i.link.clone().or_else(|| i.address.clone()).or_else(|| i.qr.clone());
    info.open = i.link.or(i.file);
    info.invoice = (i.id != 0).then_some(i.id);
    OpOut::Info(info)
}

fn confirm(app: &mut App, title: String, lines: Vec<String>, danger: bool, typed: Option<String>, op: PayOp) {
    let op = Some(Op::Pay(op));
    app.overlay = Some(Overlay::Confirm(Confirm { title, lines, danger, typed, input: String::new(), op }));
}

fn charge(app: &mut App, title: String, mut lines: Vec<String>, price: f64, danger: bool, op: PayOp) {
    let cur = app.currency();
    if let Some((have, own)) = app.data.account.data.as_ref().map(|a| (a.spendable(), a.balance)) {
        let missing = to_minor(price) - to_minor(have);
        if price > 0.0 && missing > 0 {
            let gap = money(missing as f64 / 100.0, &cur);
            app.log(Level::Warn, format!("Not enough money: {} needed, {gap} short", money(price, &cur)));
            app.overlay = Some(Overlay::Menu(Menu {
                title: format!("{} needed, {gap} short", money(price, &cur)),
                items: vec![(format!("Top up {gap}"), Action::Pay(PayAction::TopUp(Some(missing))))],
                cursor: 0,
            }));
            return;
        }
        let bonus = if have > own { " (with bonuses)" } else { "" };
        lines.push(format!("Balance after: {}{bonus}", money(have - price, &cur)));
    }
    lines.insert(0, format!("Charged from balance now: {}", money(price, &cur)));
    confirm(app, title, lines, danger, None, op);
}

fn load<F, Fut>(app: &mut App, text: &str, f: F)
where
    F: FnOnce(Client) -> Fut + Send + 'static,
    Fut: Future<Output = api::Result<Step>> + Send + 'static,
{
    app.steps += 1;
    let n = app.steps;
    app.overlay = Some(Overlay::Loading(text.into(), Wait::Step(n)));
    app.spawn(move |c| async move { Msg::Step(n, Box::new(f(c).await.map_err(|e| e.to_string()))) });
}

fn form(app: &mut App, title: String, kind: PayForm, fields: Vec<Field>) {
    app.overlay = Some(Overlay::Form(Form::new(title, FormKind::Pay(kind), fields).submit_label("Next")));
}

fn menu(app: &mut App, title: impl Into<String>, items: Vec<(String, PayAction)>) {
    let items = items.into_iter().map(|(l, a)| (l, Action::Pay(a))).collect();
    app.overlay = Some(Overlay::Menu(Menu { title: title.into(), items, cursor: 0 }));
}

fn specs(p: &Plan) -> String {
    p.specs().iter().map(|(k, v)| util::param_value(k, v)).collect::<Vec<_>>().join(" / ")
}

fn unavailable(status: &str) -> Option<&'static str> {
    match status {
        "not_enough_resources" => Some("Not enough free resources at this location"),
        "not_enough_ips" => Some("No free IP addresses at this location"),
        "not_enough_resources_and_ips" => Some("No free resources and IP addresses at this location"),
        _ => None,
    }
}

pub fn service_actions(s: &Service) -> Vec<(String, Action, bool)> {
    let id = s.id;
    let mut v = Vec::new();
    if !SERVER_TYPES.contains(&s.slug()) {
        return v;
    }
    v.push(("Upgrade plan".into(), Action::Pay(PayAction::ChangePlan(id)), false));
    if s.slug() != "dedicated" {
        v.push(("Add resources".into(), Action::Pay(PayAction::AddResources(id)), false));
    }
    if s.can("ip") {
        v.push(("Buy IPv4".into(), Action::Pay(PayAction::BuyIp(id)), false));
    }
    v
}

pub fn trigger(app: &mut App, action: PayAction) {
    match action {
        PayAction::Order => load(app, "Loading plans…", |c| async move { c.catalog().await.map(Step::Catalog) }),
        PayAction::OrderType(kind) => order_groups(app, kind),
        PayAction::OrderGroup(kind, group) => order_plans(app, kind, group),
        PayAction::OrderPlan(id) => {
            let Some(plan) = app.catalog.plans.iter().find(|p| p.id == id) else { return };
            if SERVER_TYPES.contains(&plan.type_slug.as_str()) {
                app.fetch(Source::SshKeys);
                load(app, "Loading OS list…", move |c| async move {
                    let (os, recipes) = tokio::join!(c.operating_systems(), c.os_recipes());
                    Ok(Step::OrderOptions { plan: id, os: os?, recipes: recipes.unwrap_or_default() })
                });
            } else {
                order_form(app, id, Vec::new(), Vec::new());
            }
        }
        PayAction::ChangePlan(id) => {
            let Some((plan, group, order)) = app
                .service_view(id)
                .and_then(|s| s.product.as_ref())
                .filter(|p| p.id != 0)
                .map(|p| (p.id, p.group_id, p.order))
            else {
                app.log(Level::Warn, "The plan of this service is unknown yet, refresh and retry");
                return;
            };
            load(app, "Loading bigger plans…", move |c| async move {
                let mut plans = Vec::new();
                let mut refused = Vec::new();
                for p in c.upgrades(group, plan, order).await? {
                    match c.change_plan_price(id, p.id).await {
                        Ok(price) => plans.push((p, price)),
                        Err(e @ api::ApiError::Network(_)) => return Err(e),
                        Err(e) => refused.push(format!("{}: {e}", p.name)),
                    }
                }
                Ok(Step::Upgrades { id, plans, refused })
            });
        }
        PayAction::ChangePlanTo { id, plan, name, price } => {
            let cur = app.currency();
            let term = app.service_view(id).map(|s| term_label(&s.payment_term)).unwrap_or("term");
            let lines = vec![
                format!("Then: {} per {term}", money(price.then, &cur)),
                "Going back to a smaller plan is not possible; the server may reboot.".into(),
            ];
            let title = format!("Move {} to {name}?", app.service_name(id));
            charge(app, title, lines, price.now, true, PayOp::ChangePlan { id, plan });
        }
        PayAction::AddResources(id) => load(app, "Loading available resources…", move |c| async move {
            c.resources(id).await.map(|r| Step::Resources(id, r))
        }),
        PayAction::BuyIp(id) => {
            load(app, "Loading IPv4 price…", move |c| async move { c.ip_price(id).await.map(|p| Step::BuyIp(id, p)) });
        }
        PayAction::ReplaceIp { id, key } => load(app, "Loading IPv4 price…", move |c| async move {
            c.ip_price(id).await.map(|price| Step::ReplaceIp { id, key, price })
        }),
        PayAction::FinanceMenu => menu(
            app,
            "Money",
            vec![
                ("Top up balance".into(), PayAction::TopUp(None)),
                ("Auto top-up and cards".into(), PayAction::Autopay),
                ("Order a service".into(), PayAction::Order),
            ],
        ),
        PayAction::TopUp(amount) => load(app, "Loading payment methods…", move |c| async move {
            c.pay_methods().await.map(|m| Step::TopUp(m, amount))
        }),
        PayAction::Autopay => {
            load(app, "Loading auto top-up…", |c| async move { c.autopay().await.map(Step::Autopay) });
        }
        PayAction::AutopaySetup => {
            load(app, "Loading auto top-up…", |c| async move { c.autopay().await.map(Step::AutopaySetup) });
        }
        PayAction::AutopayOff => {
            let lines = vec!["The balance is no longer topped up by itself.".into()];
            confirm(app, "Turn auto top-up off?".into(), lines, false, None, PayOp::AutopayOff);
        }
        PayAction::LinkMethod(slug) => {
            let consent = app.data.autopay.data.as_ref().and_then(|a| a.consent.clone());
            let mut lines = vec!["You confirm it on the payment page; azc never sees card details.".into()];
            terms_lines(&mut lines, consent.as_deref());
            let what = if slug == CARD { "a bank card" } else { "SBP" };
            let op = PayOp::LinkMethod { slug, consent: consent.is_some() };
            confirm(app, format!("Link {what} for auto top-up?"), lines, false, None, op);
        }
        PayAction::UnlinkMethod { id, name } => {
            let used = autopay_config(app).is_some_and(|c| c.payment_method_id == id);
            let lines = if used { vec!["Auto top-up uses it and will be turned off too.".into()] } else { Vec::new() };
            let title = format!("Unlink {}?", app.mask(&name));
            confirm(app, title, lines, true, None, PayOp::UnlinkMethod { id, autopay_off: used });
        }
        PayAction::ReferralMenu => {
            app.overlay = Some(Overlay::Menu(Menu {
                title: "Referral program".into(),
                items: vec![
                    ("Copy link".into(), Action::CopyReferral),
                    ("Withdraw earnings".into(), Action::Pay(PayAction::Withdraw)),
                ],
                cursor: 0,
            }));
        }
        PayAction::Withdraw => {
            load(app, "Loading withdrawal methods…", |c| async move { c.withdraw_methods().await.map(Step::Withdraw) });
        }
    }
}

fn autopay_config(app: &App) -> Option<&api::billing::AutopayConfig> {
    app.data.autopay.data.as_ref()?.config.as_ref()
}

fn terms_lines(lines: &mut Vec<String>, consent: Option<&str>) {
    if let Some(url) = consent {
        lines.push("By confirming you accept Aéza's recurring payment terms:".into());
        lines.push(if url.is_empty() { "see Finance on the Aéza website".into() } else { url.into() });
    }
}

fn order_groups(app: &mut App, kind: &'static str) {
    let groups = app.catalog.groups_of(kind);
    if let [only] = groups[..] {
        order_plans(app, kind, only);
        return;
    }
    let items = groups
        .into_iter()
        .map(|g| {
            let from = app.catalog.sold(kind).filter(|p| p.group() == g).filter_map(month_price).reduce(f64::min);
            let from = from.map(|p| format!(" · from {}/month", money(p, &app.currency()))).unwrap_or_default();
            (format!("{}{from}", app.catalog.group_name(g)), PayAction::OrderGroup(kind, g))
        })
        .collect();
    menu(app, "Where", items);
}

fn month_price(p: &Plan) -> Option<f64> {
    p.terms().into_iter().find(|(t, _)| t == "month").map(|(_, p)| p)
}

fn order_plans(app: &mut App, kind: &'static str, group: i64) {
    let cur = app.currency();
    let mut plans: Vec<&Plan> = app.catalog.sold(kind).filter(|p| p.group() == group).collect();
    plans.sort_by_key(|p| p.order);
    let items = plans
        .into_iter()
        .map(|p| {
            let (term, price) = month_price(p)
                .map(|x| ("month".to_string(), x))
                .or_else(|| p.terms().into_iter().next())
                .unwrap_or_default();
            let spec = specs(p);
            let spec = if spec.is_empty() { spec } else { format!(" · {spec}") };
            (format!("{}{spec} · {}/{}", p.name, money(price, &cur), term_label(&term)), PayAction::OrderPlan(p.id))
        })
        .collect();
    let title = app.catalog.group_name(group);
    menu(app, title, items);
}

fn order_form(app: &mut App, id: i64, os: Vec<Choice>, mut recipes: Vec<Choice>) {
    let Some(plan) = app.catalog.plans.iter().find(|p| p.id == id).cloned() else { return };
    let cur = app.currency();
    let server = SERVER_TYPES.contains(&plan.type_slug.as_str());
    let terms: Vec<Choice> = plan
        .terms()
        .into_iter()
        .map(|(t, p)| {
            let first = plan.first_price(&t).filter(|f| (f - p).abs() > 0.001);
            let first = first.map(|f| format!(", first {}", money(f, &cur))).unwrap_or_default();
            Choice::new(t.clone(), format!("{} — {}{first}", term_label(&t), money(p, &cur)))
        })
        .collect();
    let month = terms.iter().position(|t| t.value == "month").unwrap_or(0);
    let mut fields = vec![Field::text("name", "Name", "").req()];
    if server {
        fields[0] = fields[0].clone().len(1, 16).hint("Latin letters, digits and hyphens, up to 16");
    }
    fields.push(Field::select("term", "Payment term", terms, month));
    fields.push(Field::number("count", "Number of terms", "1").req());
    if server {
        let os: Vec<Choice> = os.into_iter().filter(|o| o.value != "iso").collect();
        if os.is_empty() {
            app.log(Level::Error, "API returned an empty OS list");
            return;
        }
        recipes.insert(0, Choice::new("", "— no recipe —"));
        fields.push(Field::select("os", "Operating system", os, 0).hint("←/→ — choose"));
        fields.push(Field::select("recipe", "Recipe", recipes, 0));
        let keys = app.data.ssh_keys.list();
        if !keys.is_empty() {
            let checks = keys.iter().map(|k| k.auto_assign).collect();
            let keys = keys.iter().map(|k| Choice::new(k.id.to_string(), k.name.clone())).collect();
            fields.push(Field::checks("keys", "SSH keys (space — toggle)", keys, checks));
        }
        if matches!(plan.type_slug.as_str(), "vps" | "hicpu") {
            fields.push(Field::toggle("backups", "Backups", false));
        }
    }
    if plan.type_slug == "soft" {
        fields.push(Field::text("ip", "Server IPv4", "").req().hint("the server the license is bound to"));
    }
    fields.push(Field::toggle("auto", "Auto-renewal", true));
    form(app, format!("Order {}", plan.name), PayForm::Order(Box::new(plan)), fields);
}

fn valid_name(s: &str) -> bool {
    s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') && !s.ends_with('-') && !s.starts_with('-')
}

fn reject(app: &mut App, mut f: Form<FormKind>, key: &str, error: impl Into<String>) {
    f.error = Some(error.into());
    f.cursor = f.fields.iter().position(|x| x.key == key).unwrap_or(0);
    app.overlay = Some(Overlay::Form(f));
}

fn range_error(app: &App, amount: i64, min: i64, max: Option<i64>) -> Option<String> {
    let cur = app.currency();
    let show = |v: i64| money(v as f64 / 100.0, &cur);
    if amount < min {
        return Some(format!("The minimum is {}", show(min)));
    }
    max.filter(|m| *m > 0 && amount > *m).map(|m| format!("The maximum is {}", show(m)))
}

const BAD_AMOUNT: &str = "Enter an amount like 500 or 499.90";

pub fn submit(app: &mut App, f: Form<FormKind>, kind: PayForm) {
    match kind {
        PayForm::Order(plan) => submit_order(app, f, plan),
        PayForm::Resources(id, list) => submit_resources(app, f, id, &list),
        PayForm::BuyIp(id, price) => {
            let domain = f.get("domain").trim_end_matches('.').to_string();
            let Some(now) = price.buy else { return };
            let cur = app.currency();
            let mut lines = vec![format!("PTR: {domain}")];
            if let Some(r) = price.renewal {
                lines.push(format!("Renewal grows by {}", money(r, &cur)));
            }
            let title = format!("Buy an IPv4 for {}?", app.service_name(id));
            charge(app, title, lines, now, false, PayOp::BuyIp { id, domain });
        }
        PayForm::TopUp(methods) => {
            let Some(amount) = util::parse_minor(&f.get("amount")) else { return reject(app, f, "amount", BAD_AMOUNT) };
            let slug = f.get("method");
            let Some(m) = methods.iter().find(|m| m.slug == slug) else { return };
            if let Some(e) = range_error(app, amount, m.min.max(1), m.max) {
                return reject(app, f, "amount", e);
            }
            let mut lines = vec![format!("Method: {}", m.name)];
            if let Some(fee) = m.fee.filter(|x| *x > 0.0) {
                lines.push(format!("The payment system adds a {}% fee", util::num(fee)));
            }
            lines.push("azc only creates the invoice; you pay on the payment page.".into());
            let title = format!("Top up {}?", money(amount as f64 / 100.0, &app.currency()));
            confirm(app, title, lines, false, None, PayOp::TopUp { method: slug, amount });
        }
        PayForm::Autopay => submit_autopay(app, f),
        PayForm::Withdraw(methods) => submit_withdraw(app, f, &methods),
    }
}

fn submit_order(app: &mut App, f: Form<FormKind>, plan: Box<Plan>) {
    let name = f.get("name");
    let server = SERVER_TYPES.contains(&plan.type_slug.as_str());
    if server && !valid_name(&name) {
        return reject(app, f, "name", "Only Latin letters, digits and hyphens inside");
    }
    let count = f.get("count").parse::<i64>().unwrap_or(0);
    if !(1..=100).contains(&count) {
        return reject(app, f, "count", "«Number of terms»: 1–100");
    }
    let ip = f.get("ip");
    if plan.type_slug == "soft" && ip.parse::<std::net::Ipv4Addr>().is_err() {
        return reject(app, f, "ip", "«Server IPv4»: not an IPv4 address");
    }
    let term = f.get("term");
    let backups = f.on("backups");
    let label = |key: &str| f.field(key).and_then(|x| x.options.get(x.idx)).map(|o| o.label.clone());
    let mut lines = vec![
        format!("Where: {}", app.catalog.group_name(plan.group())),
        format!("Term: {count} × {}", term_label(&term)),
    ];
    let mut body = json!({
        "productId": plan.id, "count": 1, "name": name, "term": term, "termCount": count,
        "autoProlong": f.on("auto"), "backups": backups, "parameters": {}
    });
    if server {
        body["parameters"]["os"] = json!(f.get("os"));
        lines.push(format!("OS: {}", label("os").unwrap_or_default()));
        let recipe = f.get("recipe");
        if !recipe.is_empty() {
            body["parameters"]["recipe"] = json!(recipe);
            lines.push(format!("Recipe: {}", label("recipe").unwrap_or_default()));
        }
        let keys: Vec<i64> = f.get("keys").split(',').filter_map(|s| s.parse().ok()).collect();
        if !keys.is_empty() {
            lines.push(format!("SSH keys: {}", keys.len()));
            body["parameters"]["sshKeyIds"] = json!(keys);
            body["sshKeyIds"] = json!(keys);
        }
    } else if plan.type_slug == "soft" {
        lines.push(format!("Server: {ip}"));
        body["parameters"]["ip"] = json!(ip);
    }
    let draft = Draft { plan, term, count, backups, lines, body };
    load(app, "Calculating the price…", move |c| async move {
        let price = c.order_price(draft.plan.id, &draft.term, draft.count).await?;
        Ok(Step::OrderPrice(draft, price))
    });
}

fn submit_resources(app: &mut App, f: Form<FormKind>, id: i64, list: &[Resource]) {
    let mut values = Map::new();
    let mut lines = Vec::new();
    for r in list {
        let (min, max) = (r.base + r.current, r.base + r.max.max(r.current));
        let Some(field) = f.fields.iter().find(|x| x.key == field_key(&r.key)) else {
            values.insert(r.key.clone(), json!(r.current));
            continue;
        };
        let total = field.get().parse::<i64>().unwrap_or(min);
        let key = field.key;
        if !(min..=max).contains(&total) {
            return reject(app, f, key, format!("«{}»: {min}–{max}, resources can only grow", resource_name(&r.key)));
        }
        if (total - r.base) % r.step != 0 {
            return reject(app, f, key, format!("«{}»: in steps of {}", resource_name(&r.key), r.step));
        }
        if total != min {
            lines.push(format!("{}: {min} → {total}", resource_name(&r.key)));
        }
        values.insert(r.key.clone(), json!(total - r.base));
    }
    if lines.is_empty() {
        return reject(app, f, "", "Nothing to change: raise at least one value");
    }
    let values = Value::Object(values);
    load(app, "Calculating the price…", move |c| async move {
        let price = c.resources_price(id, &values).await?;
        Ok(Step::ResourcesPrice { id, values, lines, price })
    });
}

fn field_key(key: &str) -> &'static str {
    match key {
        "cpu" => "cpu",
        "ram" => "ram",
        "rom" => "rom",
        _ => "",
    }
}

fn resource_name(key: &str) -> &str {
    match key {
        "cpu" => "vCPU",
        "ram" => "RAM, GB",
        "rom" => "Disk, GB",
        other => other,
    }
}

fn submit_autopay(app: &mut App, f: Form<FormKind>) {
    let Some(threshold) = util::parse_minor(&f.get("threshold")).filter(|v| *v > 0) else {
        return reject(app, f, "threshold", BAD_AMOUNT);
    };
    let Some(amount) = util::parse_minor(&f.get("amount")) else { return reject(app, f, "amount", BAD_AMOUNT) };
    if let Some(e) = range_error(app, amount, AUTOPAY_MIN, None) {
        return reject(app, f, "amount", e);
    }
    let method = f.get("method");
    let name = f.field("method").and_then(|x| x.options.get(x.idx)).map(|o| o.label.clone()).unwrap_or_default();
    let cur = app.currency();
    let show = |v: i64| money(v as f64 / 100.0, &cur);
    let consent = app.data.autopay.data.as_ref().and_then(|a| a.consent.clone());
    let mut lines = vec![
        format!("When the balance drops below {}, Aéza charges", show(threshold)),
        format!("{} from {name},", show(amount)),
        "once a day until the balance is above that level.".into(),
    ];
    terms_lines(&mut lines, consent.as_deref());
    let exists = autopay_config(app).is_some();
    let op = PayOp::Autopay { exists, consent: consent.is_some(), method, threshold, amount };
    confirm(app, "Turn auto top-up on?".into(), lines, true, None, op);
}

fn submit_withdraw(app: &mut App, f: Form<FormKind>, methods: &[WithdrawMethod]) {
    let Some(amount) = util::parse_minor(&f.get("amount")) else { return reject(app, f, "amount", BAD_AMOUNT) };
    let id = f.get("method").parse::<i64>().unwrap_or(0);
    let method = methods.iter().find(|m| m.id == id);
    let (min, max) = method.map_or((100, None), |m| (m.min.max(1), m.max));
    if let Some(e) = range_error(app, amount, min, max) {
        return reject(app, f, "amount", e);
    }
    let have = app.data.account.data.as_ref().map_or(0, |a| to_minor(a.withdraw_balance));
    if amount > have {
        let cur = app.currency();
        return reject(app, f, "amount", format!("Available: {}", money(have as f64 / 100.0, &cur)));
    }
    let title = format!("Withdraw {}?", money(amount as f64 / 100.0, &app.currency()));
    let Some(m) = method else {
        let lines = vec!["The money moves to the account balance.".into()];
        let op = PayOp::Withdraw { method: None, wallet: String::new(), amount };
        return confirm(app, title, lines, false, None, op);
    };
    let wallet = f.get("wallet");
    if wallet.is_empty() {
        return reject(app, f, "wallet", "Fill in the wallet or card number");
    }
    let mut lines = vec![format!("Method: {}", m.name), format!("To: {wallet}")];
    if let Some(fee) = fee_text(m) {
        lines.push(format!("Fee: {fee}"));
    }
    lines.push("Check the number: a sent transfer can't be returned.".into());
    confirm(app, title, lines, true, None, PayOp::Withdraw { method: Some(id), wallet, amount });
}

fn fee_text(m: &WithdrawMethod) -> Option<String> {
    let parts: Vec<String> = m
        .fee
        .filter(|f| *f > 0.0)
        .map(|f| format!("{}%", util::num(f)))
        .into_iter()
        .chain((!m.fixed_fee.is_empty() && m.fixed_fee != "0").then(|| m.fixed_fee.clone()))
        .collect();
    (!parts.is_empty()).then(|| parts.join(" + "))
}

pub fn on_step(app: &mut App, r: Res<Step>) {
    let step = match r {
        Ok(s) => s,
        Err(e) => return app.log(Level::Error, e),
    };
    match step {
        Step::Catalog(c) => {
            app.catalog = c;
            let items: Vec<(String, PayAction)> = ORDER_TYPES
                .iter()
                .filter(|(k, _)| app.catalog.sold(k).next().is_some())
                .map(|(k, name)| ((*name).to_string(), PayAction::OrderType(k)))
                .collect();
            if items.is_empty() {
                app.log(Level::Warn, "Nothing is on sale right now");
            } else {
                menu(app, "Order a service", items);
            }
        }
        Step::OrderOptions { plan, os, recipes } => order_form(app, plan, os, recipes),
        Step::OrderPrice(d, price) => {
            if let Some(why) = unavailable(&price.availability) {
                return app.log(Level::Error, why);
            }
            let (total, renewal) = if d.backups {
                (price.total_with_backups, price.renewal_with_backups)
            } else {
                (price.total, price.renewal)
            };
            let Some(total) = total else {
                return app.log(Level::Error, "API gave no price for this order, nothing was bought");
            };
            let mut lines = d.lines;
            if d.backups {
                lines.push("Backups: on".into());
            }
            if let Some(r) = renewal {
                lines.push(format!("Renewal: {} per {}", money(r, &app.currency()), term_label(&d.term)));
            }
            charge(app, format!("Order {}?", d.plan.name), lines, total, false, PayOp::Order(d.body));
        }
        Step::Upgrades { id, plans, refused } => {
            for r in &refused {
                app.log_quiet(Level::Warn, r.clone());
            }
            if plans.is_empty() {
                let text = if refused.is_empty() {
                    "There is no bigger plan at this location".to_string()
                } else {
                    format!("No bigger plan is available: {}", refused[0])
                };
                return app.log(Level::Warn, text);
            }
            let cur = app.currency();
            let term = app.service_view(id).map(|s| term_label(&s.payment_term)).unwrap_or("term");
            let items = plans
                .into_iter()
                .map(|(p, price)| {
                    let now = money(price.now, &cur);
                    let label = format!("{} · {} · {now} now, {}/{term}", p.name, specs(&p), money(price.then, &cur));
                    (label, PayAction::ChangePlanTo { id, plan: p.id, name: p.name, price })
                })
                .collect();
            let title = format!("Upgrade {}", app.service_name(id));
            menu(app, title, items);
        }
        Step::Resources(id, list) => {
            let fields: Vec<Field> = list
                .iter()
                .filter(|r| r.max > r.current && !field_key(&r.key).is_empty())
                .map(|r| {
                    let now = r.base + r.current;
                    Field::number(field_key(&r.key), resource_name(&r.key), now.to_string())
                        .req()
                        .hint(format!("now {now}, up to {}", r.base + r.max))
                })
                .collect();
            if fields.is_empty() {
                return app.log(Level::Warn, "No extra resources can be added to this service");
            }
            let title = format!("Resources — {}", app.service_name(id));
            form(app, title, PayForm::Resources(id, list), fields);
        }
        Step::ResourcesPrice { id, values, mut lines, price } => {
            if let Some(why) = unavailable(&price.availability) {
                return app.log(Level::Error, why);
            }
            let Some(now) = price.now else {
                return app.log(Level::Error, "API gave no price for these resources, nothing was bought");
            };
            let cur = app.currency();
            lines.push(format!("Renewal: {} (+{})", money(price.total, &cur), money(price.increase, &cur)));
            lines.push("Resources can't be taken back later; the server may reboot.".into());
            let title = format!("Add resources to {}?", app.service_name(id));
            charge(app, title, lines, now, true, PayOp::AddResources { id, values });
        }
        Step::BuyIp(id, price) => {
            let Some(now) = price.buy else {
                return app.log(Level::Warn, "IPv4 can't be bought for this service");
            };
            let last = app.extra.get(&id).and_then(|x| x.ipv4.list().last()).map(|ip| ip.domain.clone());
            let ptr = last.filter(|d| !d.is_empty()).unwrap_or_else(|| app.service_name(id));
            let field = Field::text("domain", "PTR (reverse DNS)", ptr).req().len(1, 255);
            let title = format!("New IPv4 — {}", money(now, &app.currency()));
            form(app, title, PayForm::BuyIp(id, price), vec![field.hint("e.g. mail.example.com")]);
        }
        Step::ReplaceIp { id, key, price } => {
            let Some(now) = price.change else {
                return app.log(Level::Warn, "The address of this service can't be replaced");
            };
            let ip = actions::find_ip(app, id, &key).map(|ip| app.mask(&ip.value)).unwrap_or_default();
            let lines = vec![
                format!("{ip} is gone for good, a random new address comes instead."),
                "Update DNS records and the server's network settings after that.".into(),
            ];
            charge(app, format!("Replace {ip}?"), lines, now, true, PayOp::ReplaceIp { id, key });
        }
        Step::TopUp(methods, amount) => {
            if methods.is_empty() {
                return app.log(Level::Warn, "No payment methods are available for this account");
            }
            let cur = app.currency();
            let show = |v: i64| money(v as f64 / 100.0, &cur);
            let options = methods
                .iter()
                .map(|m| {
                    let fee = m.fee.filter(|f| *f > 0.0).map(|f| format!(" · fee {}%", util::num(f)));
                    let max = m.max.filter(|x| *x > 0).map(|x| format!(" to {}", show(x)));
                    let label = format!(
                        "{}{} · from {}{}",
                        m.name,
                        fee.unwrap_or_default(),
                        show(m.min),
                        max.unwrap_or_default()
                    );
                    Choice::new(m.slug.clone(), label)
                })
                .collect();
            let amount = amount.map(|a| util::num(a as f64 / 100.0)).unwrap_or_default();
            let fields = vec![
                Field::text("amount", format!("Amount, {}", util::currency_symbol(&cur)), amount).req(),
                Field::select("method", "Payment method", options, 0).hint("←/→ — choose"),
            ];
            form(app, "Top up balance".into(), PayForm::TopUp(methods), fields);
        }
        Step::Autopay(a) => {
            let mut items = Vec::new();
            if !a.available {
                app.data.autopay.set(Ok(a));
                return app.log(Level::Warn, "Auto top-up is not available for this account");
            }
            if a.methods.iter().any(|m| m.status == "active") {
                let label = if a.config.is_some() { "Change auto top-up" } else { "Turn auto top-up on" };
                items.push((label.to_string(), PayAction::AutopaySetup));
            }
            if a.config.is_some() {
                items.push(("Turn auto top-up off".into(), PayAction::AutopayOff));
            }
            items.push(("Link a bank card".into(), PayAction::LinkMethod(CARD)));
            items.push(("Link SBP".into(), PayAction::LinkMethod(SBP)));
            for m in &a.methods {
                let state = if m.status == "active" { String::new() } else { format!(" ({})", m.status) };
                let label = format!("Unlink {}{state}", app.mask(&m.title()));
                items.push((label, PayAction::UnlinkMethod { id: m.id.clone(), name: m.title() }));
            }
            app.data.autopay.set(Ok(a));
            menu(app, "Auto top-up", items);
        }
        Step::AutopaySetup(a) => {
            let methods: Vec<Choice> = a
                .methods
                .iter()
                .filter(|m| m.status == "active")
                .map(|m| Choice::new(m.id.clone(), app.mask(&m.title())))
                .collect();
            let c = a.config.clone();
            app.data.autopay.set(Ok(a));
            if methods.is_empty() {
                return app.log(Level::Warn, "Link a bank card or SBP first");
            }
            let idx = c.as_ref().and_then(|c| methods.iter().position(|m| m.value == c.payment_method_id)).unwrap_or(0);
            let show = |v: Option<f64>| v.map(util::num).unwrap_or_default();
            let fields = vec![
                Field::text(
                    "threshold",
                    "When the balance is below",
                    show(c.as_ref().map(|c| c.balance_amount_threshold)),
                )
                .req(),
                Field::text("amount", "Charge", show(c.as_ref().map(|c| c.payment_amount))).req().hint("at least 100"),
                Field::select("method", "From", methods, idx),
            ];
            form(app, "Auto top-up".into(), PayForm::Autopay, fields);
        }
        Step::Withdraw(mut methods) => {
            methods.retain(|m| m.id != 0 && !m.needs_documents());
            let have = app.data.account.data.as_ref().map_or(0.0, |a| a.withdraw_balance);
            if have <= 0.0 {
                return app.log(Level::Warn, "There is nothing to withdraw yet");
            }
            let cur = app.currency();
            let mut options = vec![Choice::new("0", "To the account balance")];
            options.extend(methods.iter().map(|m| {
                let fee = fee_text(m).map(|f| format!(" · fee {f}")).unwrap_or_default();
                Choice::new(m.id.to_string(), format!("{}{fee} · from {}", m.name, money(m.min as f64 / 100.0, &cur)))
            }));
            let fields = vec![
                Field::select("method", "Where", options, 0).hint("←/→ — choose"),
                Field::text("amount", "Amount", util::num(have))
                    .req()
                    .hint(format!("available {}", app.mask(&money(have, &cur)))),
                Field::text("wallet", "Wallet or card number", "").hint("not needed for the account balance"),
            ];
            form(app, "Withdraw referral earnings".into(), PayForm::Withdraw(methods), fields);
        }
    }
}

pub fn watch_invoice(app: &mut App, id: i64) {
    let now = Instant::now();
    app.invoices.retain(|w| w.id != id);
    app.invoices.push(InvoiceWatch { id, next: now + POLL_EVERY, until: now + POLL_FOR });
}

pub fn poll_invoices(app: &mut App) {
    let now = Instant::now();
    app.invoices.retain(|w| w.until > now);
    let mut due = Vec::new();
    for w in app.invoices.iter_mut().filter(|w| w.next <= now) {
        w.next = now + POLL_EVERY;
        due.push(w.id);
    }
    for id in due {
        app.spawn(move |c| async move { Msg::Invoice(id, c.invoice(id).await.map_err(|e| e.to_string())) });
    }
}

pub fn on_invoice(app: &mut App, id: i64, r: Res<Invoice>) {
    if !app.invoices.iter().any(|w| w.id == id) {
        return;
    }
    let (level, text) = match r.as_ref().map(|i| i.status.as_str()) {
        Ok("performed") => (Level::Ok, "is paid, the balance is topped up"),
        Ok("cancelled") => (Level::Warn, "is cancelled"),
        Ok("failed") => (Level::Error, "failed: the payment did not go through"),
        Ok(_) => return,
        Err(e) => return app.log_quiet(Level::Warn, format!("invoice #{id}: {e}")),
    };
    app.invoices.retain(|w| w.id != id);
    if matches!(&app.overlay, Some(Overlay::Info(i)) if i.invoice == Some(id)) {
        app.overlay = None;
    }
    app.log(level, format!("Invoice #{id} {text}"));
    app.fetch(Source::Account);
    app.fetch(Source::Transactions);
}

pub fn after_paid(app: &mut App, service: Option<i64>) {
    for src in [Source::Services, Source::Expiring, Source::Account, Source::Transactions] {
        app.fetch(src);
    }
    app.fast_until = Some(Instant::now() + Duration::from_secs(120));
    if let Some(id) = service {
        actions::reload_service(app, id);
    } else if app.detail.is_none() {
        app.set_section(Section::Services(None));
    }
}
