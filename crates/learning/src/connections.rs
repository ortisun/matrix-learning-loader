//! Connections graph (ADR 0029): the learner's lessons, notes, highlights,
//! missed questions and drawings as one graph of related subjects.
//!
//! Edges come from four sources, strongest first: a connection the learner
//! made, an item that belongs to a lesson (its note, highlight or missed
//! question), a mention of an item's title in a note, and two subjects whose
//! texts share their distinctive words. The last one also feeds suggestions:
//! related items the learner has not connected yet, other tracks first.

use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Lesson,
    Note,
    Highlight,
    Question,
    Drawing,
}

impl Kind {
    pub const ALL: [Kind; 5] = [
        Kind::Lesson,
        Kind::Note,
        Kind::Highlight,
        Kind::Question,
        Kind::Drawing,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Lesson => "lesson",
            Kind::Note => "note",
            Kind::Highlight => "highlight",
            Kind::Question => "question",
            Kind::Drawing => "drawing",
        }
    }

    pub fn parse(value: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|kind| kind.as_str() == value)
    }

    /// The prefix of the item ids of this kind.
    fn prefix(self) -> char {
        match self {
            Kind::Lesson => 'l',
            Kind::Note => 'n',
            Kind::Highlight => 'h',
            Kind::Question => 'q',
            Kind::Drawing => 'd',
        }
    }
}

/// A stable item id: `l:{program}/{lesson}` for a lesson in any edition and
/// language, `n:`, `h:`, `q:` or `d:` and a UUID for the learner's items.
pub fn item_id(kind: Kind, key: &str) -> String {
    format!("{}:{key}", kind.prefix())
}

/// Checks a posted item id; the kind follows from its prefix.
pub fn parse_item_id(value: &str) -> Option<Kind> {
    let (prefix, key) = value.split_once(':')?;
    let kind = Kind::ALL
        .into_iter()
        .find(|kind| prefix.len() == 1 && prefix.starts_with(kind.prefix()))?;
    let valid = match kind {
        Kind::Lesson => key.split_once('/').is_some_and(|(program, lesson)| {
            [program, lesson].iter().all(|part| {
                !part.is_empty()
                    && part.len() <= 120
                    && part
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            })
        }),
        _ => key.len() == 36 && key.chars().all(|c| c.is_ascii_hexdigit() || c == '-'),
    };
    valid.then_some(kind)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    pub kind: Kind,
    pub title: String,
    /// The program of the track the item belongs to; a standalone note or
    /// drawing has none.
    pub track: Option<String>,
    /// The lesson id the item belongs to: a lesson note, highlight or missed
    /// question.
    pub parent: Option<String>,
    /// Text read for mentions and related subjects.
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Relation {
    /// The learner connected the two items.
    Link,
    /// The item belongs to the lesson.
    Part,
    /// A note or highlight names the other item.
    Mention,
    /// The two texts share their distinctive words.
    Related,
}

impl Relation {
    pub fn as_str(self) -> &'static str {
        match self {
            Relation::Link => "link",
            Relation::Part => "part",
            Relation::Mention => "mention",
            Relation::Related => "related",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Edge {
    pub from: usize,
    pub to: usize,
    pub relation: Relation,
}

#[derive(Clone, Debug)]
pub struct Graph {
    pub items: Vec<Item>,
    pub edges: Vec<Edge>,
    /// Similarity of item pairs (`a < b`) above the suggestion threshold.
    similar: Vec<(usize, usize, f64)>,
}

/// Lessons keep their two closest subjects as edges.
const RELATED_PER_LESSON: usize = 2;
const RELATED_MIN: f64 = 0.2;
const SUGGESTION_MIN: f64 = 0.12;
const MENTION_MIN_CHARS: usize = 4;

impl Graph {
    /// Builds the graph from the items and the learner's connections, given
    /// as pairs of item ids. Unknown ids are ignored.
    pub fn build(items: Vec<Item>, links: &[(String, String)]) -> Graph {
        let index: HashMap<&str, usize> = items
            .iter()
            .enumerate()
            .map(|(i, item)| (item.id.as_str(), i))
            .collect();
        let mut best: HashMap<(usize, usize), Relation> = HashMap::new();
        let mut add = |a: usize, b: usize, relation: Relation| {
            if a == b {
                return;
            }
            let key = (a.min(b), a.max(b));
            best.entry(key)
                .and_modify(|current| *current = (*current).min(relation))
                .or_insert(relation);
        };
        for (a, b) in links {
            if let (Some(&a), Some(&b)) = (index.get(a.as_str()), index.get(b.as_str())) {
                add(a, b, Relation::Link);
            }
        }
        for (i, item) in items.iter().enumerate() {
            if let Some(&parent) = item.parent.as_deref().and_then(|p| index.get(p)) {
                add(i, parent, Relation::Part);
            }
        }
        for (a, b) in mentions(&items) {
            add(a, b, Relation::Mention);
        }
        let similar = similarity(&items);
        let mut per_lesson: HashMap<usize, Vec<(usize, f64)>> = HashMap::new();
        for &(a, b, score) in &similar {
            if items[a].kind == Kind::Lesson
                && items[b].kind == Kind::Lesson
                && score >= RELATED_MIN
            {
                per_lesson.entry(a).or_default().push((b, score));
                per_lesson.entry(b).or_default().push((a, score));
            }
        }
        for (a, mut near) in per_lesson {
            near.sort_by(|x, y| y.1.total_cmp(&x.1).then(x.0.cmp(&y.0)));
            for (b, _) in near.into_iter().take(RELATED_PER_LESSON) {
                add(a, b, Relation::Related);
            }
        }
        let mut edges: Vec<Edge> = best
            .into_iter()
            .map(|((from, to), relation)| Edge { from, to, relation })
            .collect();
        edges.sort_by_key(|edge| (edge.from, edge.to));
        Graph {
            items,
            edges,
            similar,
        }
    }

    pub fn find(&self, id: &str) -> Option<usize> {
        self.items.iter().position(|item| item.id == id)
    }

    pub fn degree(&self, item: usize) -> usize {
        self.edges
            .iter()
            .filter(|edge| edge.from == item || edge.to == item)
            .count()
    }

    /// The other item of each edge of `item`, with the relation.
    pub fn neighbors(&self, item: usize) -> Vec<(usize, Relation)> {
        let mut near: Vec<(usize, Relation)> = self
            .edges
            .iter()
            .filter_map(|edge| {
                if edge.from == item {
                    Some((edge.to, edge.relation))
                } else if edge.to == item {
                    Some((edge.from, edge.relation))
                } else {
                    None
                }
            })
            .collect();
        near.sort_by_key(|&(other, relation)| (relation, other));
        near
    }

    /// Items at most `depth` edges away from `center`, the center included.
    pub fn within(&self, center: usize, depth: usize) -> HashSet<usize> {
        let mut seen = HashSet::from([center]);
        let mut frontier = vec![center];
        for _ in 0..depth {
            let mut next = Vec::new();
            for &item in &frontier {
                for (other, _) in self.neighbors(item) {
                    if seen.insert(other) {
                        next.push(other);
                    }
                }
            }
            frontier = next;
        }
        seen
    }

    /// The graph of the `keep` items and the edges among them, in `keep`
    /// order, for drawing a view on its own.
    pub fn subgraph(&self, keep: &[usize]) -> Graph {
        let position: HashMap<usize, usize> = keep
            .iter()
            .enumerate()
            .map(|(new, &old)| (old, new))
            .collect();
        let edges = self
            .edges
            .iter()
            .filter_map(|edge| {
                let (from, to) = (*position.get(&edge.from)?, *position.get(&edge.to)?);
                Some(Edge {
                    from: from.min(to),
                    to: from.max(to),
                    relation: edge.relation,
                })
            })
            .collect();
        let similar = self
            .similar
            .iter()
            .filter_map(|&(a, b, score)| {
                let (a, b) = (*position.get(&a)?, *position.get(&b)?);
                Some((a.min(b), a.max(b), score))
            })
            .collect();
        Graph {
            items: keep.iter().map(|&i| self.items[i].clone()).collect(),
            edges,
            similar,
        }
    }

    /// An edge between items of two different tracks.
    pub fn is_bridge(&self, edge: &Edge) -> bool {
        match (&self.items[edge.from].track, &self.items[edge.to].track) {
            (Some(a), Some(b)) => a != b,
            _ => false,
        }
    }

    /// Related items `item` is not directly connected to, items of another
    /// track first and then by similarity.
    pub fn suggestions(&self, item: usize, limit: usize) -> Vec<(usize, f64)> {
        let connected: HashSet<usize> = self.neighbors(item).into_iter().map(|(o, _)| o).collect();
        let track = &self.items[item].track;
        let mut found: Vec<(usize, f64)> = self
            .similar
            .iter()
            .filter_map(|&(a, b, score)| {
                let other = if a == item {
                    b
                } else if b == item {
                    a
                } else {
                    return None;
                };
                (!connected.contains(&other)).then_some((other, score))
            })
            .collect();
        found.sort_by(|x, y| {
            let other_track =
                |i: usize| track.is_some() && self.items[i].track.as_ref() != track.as_ref();
            other_track(y.0)
                .cmp(&other_track(x.0))
                .then(y.1.total_cmp(&x.1))
                .then(x.0.cmp(&y.0))
        });
        found.truncate(limit);
        found
    }
}

/// Lower-cased text with every run of non-alphanumeric characters as one
/// space, padded so that whole phrases can be searched with spaces around.
fn normalized(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push(' ');
    let mut space = true;
    for c in text.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            out.push(c);
            space = false;
        } else if !space {
            out.push(' ');
            space = true;
        }
    }
    if !space {
        out.push(' ');
    }
    out
}

/// Pairs `(note, item)` where a note's or highlight's title or text names
/// the item's title as a whole phrase; a `[[title]]` link counts as well.
fn mentions(items: &[Item]) -> Vec<(usize, usize)> {
    let titles: Vec<String> = items.iter().map(|item| normalized(&item.title)).collect();
    let mut found = Vec::new();
    for (i, item) in items.iter().enumerate() {
        if !matches!(item.kind, Kind::Note | Kind::Highlight) {
            continue;
        }
        let text = normalized(&format!("{} {}", item.title, item.text));
        for (j, title) in titles.iter().enumerate() {
            if i != j
                && title.trim().chars().count() >= MENTION_MIN_CHARS
                && items[j].parent.as_deref() != Some(item.id.as_str())
                && item.parent.as_deref() != Some(items[j].id.as_str())
                && text.contains(title.as_str())
            {
                found.push((i, j));
            }
        }
    }
    found
}

/// Short function words of English and Portuguese, left out of similarity.
const STOPWORDS: &[&str] = &[
    "the", "and", "for", "with", "that", "this", "from", "are", "you", "your", "not", "but", "can",
    "use", "uses", "used", "all", "one", "its", "into", "when", "then", "than", "each", "only",
    "also", "has", "have", "will", "does", "how", "what", "which", "who", "why", "out", "any",
    "more", "most", "such", "they", "them", "their", "there", "these", "those", "was", "were",
    "been", "being", "would", "should", "could", "about", "over", "under", "after", "before",
    "para", "com", "que", "uma", "dos", "das", "por", "não", "nao", "como", "mais", "seu", "sua",
    "seus", "suas", "ele", "ela", "eles", "elas", "isso", "este", "esta", "esse", "essa", "nos",
    "nas", "num", "numa", "pelo", "pela", "pelos", "pelas", "ser", "são", "sao", "tem", "têm",
    "foi", "quando", "onde", "qual", "quais", "também", "tambem", "entre", "sobre", "até", "ate",
    "sem", "mas", "muito", "cada", "outro", "outra", "mesmo", "mesma", "aqui", "ainda", "depois",
    "antes", "você", "voce", "pode", "podem", "deve", "devem", "faz", "fazer", "ver", "aula",
    "lesson",
];

/// Folds a plural to its singular: "policies" to "policy", "pods" to "pod".
fn singular(word: &str) -> &str {
    if word.chars().count() > 4 {
        if let Some(stem) = word.strip_suffix("ies") {
            return stem;
        }
        if word.ends_with('s') && !word.ends_with("ss") && !word.ends_with("us") {
            return &word[..word.len() - 1];
        }
    }
    word
}

fn terms(text: &str) -> HashMap<String, f64> {
    let mut counts: HashMap<String, f64> = HashMap::new();
    for word in normalized(text).split(' ') {
        if word.chars().count() >= 3
            && !word.chars().all(|c| c.is_ascii_digit())
            && !STOPWORDS.contains(&word)
        {
            *counts.entry(singular(word).to_owned()).or_default() += 1.0;
        }
    }
    counts
}

/// TF-IDF cosine similarity of every pair of items with text, above the
/// suggestion threshold. A title counts twice.
fn similarity(items: &[Item]) -> Vec<(usize, usize, f64)> {
    let docs: Vec<(usize, HashMap<String, f64>)> = items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let title = &item.title;
            (i, terms(&format!("{title} {title} {}", item.text)))
        })
        .filter(|(_, terms)| !terms.is_empty())
        .collect();
    let mut frequency: HashMap<&str, f64> = HashMap::new();
    for (_, terms) in &docs {
        for term in terms.keys() {
            *frequency.entry(term.as_str()).or_default() += 1.0;
        }
    }
    let total = docs.len() as f64;
    let vectors: Vec<(usize, HashMap<&str, f64>)> = docs
        .iter()
        .map(|(i, terms)| {
            let mut vector: HashMap<&str, f64> = terms
                .iter()
                .map(|(term, count)| {
                    let idf = ((total + 1.0) / (frequency[term.as_str()] + 1.0)).ln() + 1.0;
                    (term.as_str(), (1.0 + count.ln()) * idf)
                })
                .collect();
            let norm = vector.values().map(|w| w * w).sum::<f64>().sqrt();
            vector.values_mut().for_each(|w| *w /= norm);
            (*i, vector)
        })
        .collect();
    let mut pairs = Vec::new();
    for (x, (a, va)) in vectors.iter().enumerate() {
        for (b, vb) in &vectors[x + 1..] {
            let (small, large) = if va.len() <= vb.len() {
                (va, vb)
            } else {
                (vb, va)
            };
            let score: f64 = small
                .iter()
                .filter_map(|(term, w)| large.get(term).map(|v| w * v))
                .sum();
            if score >= SUGGESTION_MIN {
                pairs.push(((*a).min(*b), (*a).max(*b), score));
            }
        }
    }
    pairs
}

/// Positions of the items in a `width` × `height` box with a margin, by a
/// force-directed layout: connected items pull together, all items push
/// apart. Each track starts in its own sector, so tracks form regions, and
/// the result depends only on the graph.
pub fn layout(graph: &Graph, width: f64, height: f64, margin: f64) -> Vec<(f64, f64)> {
    let n = graph.items.len();
    if n == 0 {
        return Vec::new();
    }
    let (cx, cy) = (width / 2.0, height / 2.0);
    let mut tracks: Vec<&str> = graph
        .items
        .iter()
        .filter_map(|item| item.track.as_deref())
        .collect();
    tracks.sort_unstable();
    tracks.dedup();
    let mut position: Vec<(f64, f64)> = graph
        .items
        .iter()
        .map(|item| {
            let hash = item.id.bytes().fold(2166136261u32, |h, b| {
                (h ^ u32::from(b)).wrapping_mul(16777619)
            });
            let jitter = f64::from(hash % 1000) / 1000.0;
            let angle = match item.track.as_deref() {
                Some(track) => {
                    let sector = tracks.iter().position(|t| *t == track).unwrap_or(0) as f64;
                    (sector + 0.2 + 0.6 * jitter) / tracks.len() as f64 * std::f64::consts::TAU
                }
                None => jitter * std::f64::consts::TAU,
            };
            let radius = if item.track.is_some() { 0.32 } else { 0.12 }
                + 0.1 * f64::from((hash >> 10) % 100) / 100.0;
            (
                cx + angle.cos() * radius * width,
                cy + angle.sin() * radius * height,
            )
        })
        .collect();
    // The forces work in their own units; the result is scaled into the box
    // at the end, so no item is pushed against an edge.
    let k = 100.0;
    let iterations = 300;
    for step in 0..iterations {
        let temperature = 60.0 * (1.0 - step as f64 / iterations as f64) + 1.0;
        let mut shift = vec![(0.0f64, 0.0f64); n];
        for a in 0..n {
            for b in a + 1..n {
                let (dx, dy) = (position[a].0 - position[b].0, position[a].1 - position[b].1);
                let distance = (dx * dx + dy * dy).sqrt().max(0.01);
                let force = k * k / distance;
                let (fx, fy) = (dx / distance * force, dy / distance * force);
                shift[a].0 += fx;
                shift[a].1 += fy;
                shift[b].0 -= fx;
                shift[b].1 -= fy;
            }
        }
        for edge in &graph.edges {
            let (a, b) = (edge.from, edge.to);
            let (dx, dy) = (position[a].0 - position[b].0, position[a].1 - position[b].1);
            let distance = (dx * dx + dy * dy).sqrt().max(0.01);
            let strength = match edge.relation {
                Relation::Part => 1.6,
                Relation::Link | Relation::Mention => 1.0,
                Relation::Related => 0.5,
            };
            let force = distance * distance / k * strength;
            let (fx, fy) = (dx / distance * force, dy / distance * force);
            shift[a].0 -= fx;
            shift[a].1 -= fy;
            shift[b].0 += fx;
            shift[b].1 += fy;
        }
        for (i, (sx, sy)) in shift.into_iter().enumerate() {
            // A pull to the middle that grows with the distance keeps
            // unconnected items around the rest instead of drifting away.
            let (sx, sy) = (
                sx + (cx - position[i].0) * 0.6,
                sy + (cy - position[i].1) * 0.6,
            );
            let length = (sx * sx + sy * sy).sqrt().max(0.01);
            let moved = length.min(temperature);
            position[i].0 += sx / length * moved;
            position[i].1 += sy / length * moved;
        }
    }
    fit(&mut position, width, height, margin);
    position
}

/// Scales and centres the positions into the box, keeping their proportions.
fn fit(position: &mut [(f64, f64)], width: f64, height: f64, margin: f64) {
    let (mut min_x, mut max_x, mut min_y, mut max_y) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for &(x, y) in position.iter() {
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    }
    let (span_x, span_y) = ((max_x - min_x).max(1.0), (max_y - min_y).max(1.0));
    let scale = ((width - 2.0 * margin) / span_x).min((height - 2.0 * margin) / span_y);
    let (offset_x, offset_y) = (
        (width - span_x * scale) / 2.0,
        (height - span_y * scale) / 2.0,
    );
    for point in position.iter_mut() {
        point.0 = offset_x + (point.0 - min_x) * scale;
        point.1 = offset_y + (point.1 - min_y) * scale;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lesson(program: &str, lesson: &str, title: &str, text: &str) -> Item {
        Item {
            id: item_id(Kind::Lesson, &format!("{program}/{lesson}")),
            kind: Kind::Lesson,
            title: title.into(),
            track: Some(program.into()),
            parent: None,
            text: text.into(),
        }
    }

    fn note(id: &str, title: &str, text: &str, parent: Option<&str>) -> Item {
        Item {
            id: item_id(Kind::Note, id),
            kind: Kind::Note,
            title: title.into(),
            track: None,
            parent: parent.map(str::to_owned),
            text: text.into(),
        }
    }

    const N1: &str = "00000000-0000-4000-8000-000000000001";
    const N2: &str = "00000000-0000-4000-8000-000000000002";

    fn sample() -> Graph {
        let policy = lesson(
            "cka",
            "networkpolicy",
            "NetworkPolicy",
            "A NetworkPolicy isolates pods: ingress and egress traffic is denied unless a policy selects the pod and allows the traffic from a namespace selector.",
        );
        let services = lesson(
            "cka",
            "services",
            "Services",
            "A Service gives pods a stable virtual IP and DNS name; kube-proxy routes traffic to the selected pods.",
        );
        let groups = lesson(
            "aws",
            "security-groups",
            "Security Groups",
            "Security groups isolate an instance: ingress and egress traffic is denied unless a rule allows the traffic from a source group.",
        );
        let unrelated = lesson(
            "aws",
            "billing",
            "Billing and pricing",
            "Pricing models, savings plans and reserved capacity reduce the monthly bill.",
        );
        let lesson_note = note(
            N1,
            "Selecionou, isolou",
            "Isolamento é por Pod.",
            Some("l:cka/networkpolicy"),
        );
        let checklist = note(
            N2,
            "Checklist pós-apply",
            "Depois de aplicar uma NetworkPolicy, testar o DNS dos Services com um Pod temporário.",
            None,
        );
        Graph::build(
            vec![policy, services, groups, unrelated, lesson_note, checklist],
            &[("l:cka/services".into(), format!("n:{N2}"))],
        )
    }

    fn relation(graph: &Graph, a: &str, b: &str) -> Option<Relation> {
        let (a, b) = (graph.find(a)?, graph.find(b)?);
        graph
            .edges
            .iter()
            .find(|edge| (edge.from, edge.to) == (a.min(b), a.max(b)))
            .map(|edge| edge.relation)
    }

    #[test]
    fn item_ids_name_their_kind_and_reject_anything_else() {
        assert_eq!(parse_item_id("l:cka/networkpolicy"), Some(Kind::Lesson));
        assert_eq!(parse_item_id(&format!("n:{N1}")), Some(Kind::Note));
        assert_eq!(parse_item_id(&format!("h:{N1}")), Some(Kind::Highlight));
        assert_eq!(
            parse_item_id("l:cka"),
            None,
            "a lesson needs program and lesson"
        );
        assert_eq!(parse_item_id("l:cka/../x y"), None);
        assert_eq!(parse_item_id("n:not-a-uuid"), None);
        assert_eq!(parse_item_id("x:cka/a"), None);
        assert_eq!(parse_item_id(""), None);
    }

    #[test]
    fn edges_come_from_links_parts_mentions_and_related_subjects() {
        let graph = sample();
        assert_eq!(
            relation(&graph, &format!("n:{N1}"), "l:cka/networkpolicy"),
            Some(Relation::Part)
        );
        // The learner's connection wins over the mention of "Services".
        assert_eq!(
            relation(&graph, "l:cka/services", &format!("n:{N2}")),
            Some(Relation::Link)
        );
        assert_eq!(
            relation(&graph, &format!("n:{N2}"), "l:cka/networkpolicy"),
            Some(Relation::Mention)
        );
        assert_eq!(
            relation(&graph, "l:cka/networkpolicy", "l:aws/security-groups"),
            Some(Relation::Related)
        );
        assert_eq!(
            relation(&graph, "l:aws/billing", "l:cka/networkpolicy"),
            None
        );
        assert_eq!(
            graph.edges.iter().filter(|e| graph.is_bridge(e)).count(),
            1,
            "NetworkPolicy ↔ Security Groups"
        );
    }

    #[test]
    fn neighborhoods_grow_by_one_edge_per_level() {
        let graph = sample();
        let policy = graph.find("l:cka/networkpolicy").unwrap();
        let near = graph.within(policy, 1);
        assert!(near.contains(&graph.find(&format!("n:{N1}")).unwrap()));
        assert!(!near.contains(&graph.find("l:aws/billing").unwrap()));
        assert!(graph.within(policy, 2).len() >= near.len());
        assert_eq!(graph.within(policy, 0), HashSet::from([policy]));
    }

    #[test]
    fn suggestions_skip_connected_items_and_prefer_other_tracks() {
        let graph = sample();
        let services = graph.find("l:cka/services").unwrap();
        let suggested = graph.suggestions(services, 3);
        let connected: Vec<usize> = graph
            .neighbors(services)
            .into_iter()
            .map(|(o, _)| o)
            .collect();
        assert!(suggested.iter().all(|(item, _)| !connected.contains(item)));
        if let Some((first, _)) = suggested.first() {
            let other_track = suggested
                .iter()
                .any(|(i, _)| graph.items[*i].track.as_deref() == Some("aws"));
            if other_track {
                assert_eq!(graph.items[*first].track.as_deref(), Some("aws"));
            }
        }
    }

    #[test]
    fn a_subgraph_keeps_the_edges_among_its_items() {
        let graph = sample();
        let policy = graph.find("l:cka/networkpolicy").unwrap();
        let part = graph.find(&format!("n:{N1}")).unwrap();
        let billing = graph.find("l:aws/billing").unwrap();
        let sub = graph.subgraph(&[part, policy, billing]);
        assert_eq!(sub.items[0].id, format!("n:{N1}"));
        assert_eq!(
            sub.edges,
            vec![Edge {
                from: 0,
                to: 1,
                relation: Relation::Part
            }]
        );
    }

    #[test]
    fn a_note_title_naming_a_lesson_is_a_mention() {
        let items = vec![
            lesson("cka", "deployments", "Deployments", "x"),
            note(
                N1,
                "Feynman · Deployments",
                "A deployment keeps copies running.",
                None,
            ),
        ];
        assert_eq!(mentions(&items), vec![(1, 0)]);
    }

    #[test]
    fn short_titles_and_own_parents_are_not_mentions() {
        let items = vec![
            lesson("cka", "io", "IO", "x"),
            note(N1, "Nota", "IO is everywhere", None),
        ];
        assert!(mentions(&items).is_empty());
    }

    #[test]
    fn the_layout_is_stable_and_stays_inside_the_box() {
        let graph = sample();
        let first = layout(&graph, 800.0, 600.0, 40.0);
        assert_eq!(first, layout(&graph, 800.0, 600.0, 40.0));
        assert!(
            first
                .iter()
                .all(|&(x, y)| (40.0..=760.0).contains(&x) && (40.0..=560.0).contains(&y))
        );
        let policy = graph.find("l:cka/networkpolicy").unwrap();
        let part = graph.find(&format!("n:{N1}")).unwrap();
        let billing = graph.find("l:aws/billing").unwrap();
        let distance = |a: usize, b: usize| {
            ((first[a].0 - first[b].0).powi(2) + (first[a].1 - first[b].1).powi(2)).sqrt()
        };
        assert!(
            distance(policy, part) < distance(policy, billing),
            "a lesson's note sits close to it"
        );
        assert!(layout(&Graph::build(vec![], &[]), 800.0, 600.0, 40.0).is_empty());
    }
}

/// Calibration on exported lessons: `CONNECTIONS_LESSONS=file.tsv cargo test
/// -p learning-domain calibrate -- --ignored --nocapture`, one
/// `program<TAB>title<TAB>text` per line.
#[cfg(test)]
#[test]
#[ignore]
fn calibrate() {
    let path = std::env::var("CONNECTIONS_LESSONS").expect("CONNECTIONS_LESSONS");
    let items: Vec<Item> = std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .enumerate()
        .filter_map(|(i, line)| {
            let mut parts = line.splitn(3, '\t');
            let (program, title, text) = (parts.next()?, parts.next()?, parts.next()?);
            Some(Item {
                id: item_id(Kind::Lesson, &format!("{program}/l{i}")),
                kind: Kind::Lesson,
                title: title.into(),
                track: Some(program.into()),
                parent: None,
                text: text.replace("\\n", " "),
            })
        })
        .collect();
    let graph = Graph::build(items, &[]);
    let mut scores: Vec<f64> = graph.similar.iter().map(|s| s.2).collect();
    scores.sort_by(|a, b| b.total_cmp(a));
    let at = |q: f64| {
        scores
            .get((scores.len() as f64 * q) as usize)
            .copied()
            .unwrap_or(0.0)
    };
    eprintln!(
        "{} items, {} pairs >= {SUGGESTION_MIN}; p1 {:.3} p5 {:.3} p20 {:.3} p50 {:.3}",
        graph.items.len(),
        scores.len(),
        at(0.01),
        at(0.05),
        at(0.2),
        at(0.5)
    );
    eprintln!(
        "{} edges, {} bridges",
        graph.edges.len(),
        graph.edges.iter().filter(|e| graph.is_bridge(e)).count()
    );
    let mut bridges: Vec<&(usize, usize, f64)> = graph
        .similar
        .iter()
        .filter(|(a, b, _)| graph.items[*a].track != graph.items[*b].track)
        .collect();
    bridges.sort_by(|x, y| y.2.total_cmp(&x.2));
    for (a, b, s) in bridges.into_iter().take(15) {
        eprintln!(
            "  bridge {s:.3}  {} [{}] ~ {} [{}]",
            graph.items[*a].title,
            graph.items[*a].track.as_deref().unwrap_or(""),
            graph.items[*b].title,
            graph.items[*b].track.as_deref().unwrap_or("")
        );
    }
    for i in (0..graph.items.len().min(400)).step_by(7) {
        let near: Vec<String> = graph
            .neighbors(i)
            .into_iter()
            .map(|(o, r)| format!("{} ({})", graph.items[o].title, r.as_str()))
            .collect();
        eprintln!("  {} -> {:?}", graph.items[i].title, near);
    }
}
