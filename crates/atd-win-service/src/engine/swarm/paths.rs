use crate::library::flow::Flow;

/// Ports are indexed by node order, not by node ID. None means unresolved,
/// Some([]) means the branch is closed. Wait for every upstream decision so
/// parallel paths merge once, in graph order, regardless of model latency.
pub fn ready(
    flow: &Flow,
    ports: &[Option<Vec<usize>>],
    results: &[String],
    i: usize,
) -> Option<(bool, String)> {
    let node = &flow.nodes[i];
    let mut inputs = Vec::new();
    for (j, parent) in flow.nodes.iter().enumerate() {
        for &(from, to, port) in &flow.edges {
            if from == parent.id && to == node.id && ports[j].as_ref()?.contains(&port) {
                inputs.push(results[j].as_str());
                break;
            }
        }
    }
    Some((
        node.kind == "start" || !inputs.is_empty(),
        inputs.join("\n\n"),
    ))
}
