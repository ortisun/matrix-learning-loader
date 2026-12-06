# Selecting foundations in two topic briefs

## Kubernetes NetworkPolicy for an application team

**Job and entry check.** An engineer must allow a frontend to reach an API while preserving isolation from another workload. Both Pods have IP addresses. Does a route to the API mean the connection to TCP port 8443 is allowed? Ask the learner to draw the path and identify what each fact establishes.

| Foundation to research | Where it pays off | Teaching decision |
|---|---|---|
| IP addressing and routing (OSI layer 3) | A route determines where to forward a packet. Even a correctly permitted connection needs a working path. | Trace one source and destination across the network. For a learner missing the path model, reuse the CKA lesson on Pod networking before diagnosing the policy. |
| Transport protocols and ports (layer 4) | A rule admitting TCP on port 8443 tells the team which connection can be attempted. It does not establish that the server is listening or that a particular HTTP request will succeed. | Annotate the same path with protocol and destination port. Compare two attempted connections that differ in one of those fields. |
| Selection, direction and enforcement | Even with a working route and listener, an isolated source's egress and an isolated destination's ingress must both permit the connection. Enforcement requires a network plugin that implements the policy. | Walk through the selected Pods and applicable directions. Reuse the packet-filtering lesson for the connection model. Tie each check back to the original request. |

Search the CKA package for [Pod networking](../../../../content/programs/cncf/cka/lessons/pod-to-pod-networking-and-cni.en-US.json) and [packet filtering](../../../../content/programs/cncf/cka/lessons/packet-filtering-and-connection-tracking.en-US.json). These are authoring inputs. Verify edition, language and learner access before directing the reader to one. For this task the full seven-layer taxonomy adds little. DNS becomes directly relevant in a later case where reaching the IP succeeds and resolving the name fails. [Kubernetes NetworkPolicy](https://kubernetes.io/docs/concepts/services-networking/network-policies/)

**Transfer and feedback.** In the worked case, the source has unrestricted egress and destination ingress permits the frontend. In the handoff case, the same frontend is now isolated for egress with no rule allowing the connection. Ask the learner to annotate the first unmet condition and specify one expected permitted connection and one expected blocked connection after the change. Adding another destination ingress rule leaves the unmet source-side condition in place. A learner who can already justify both directions can start at this case.

## Explaining a change in an operational report

**Job and entry check.** A service lead must brief a manager on late requests. Last month 8 out of 100 were late. This month 10 out of 100 were late. Ask the learner to finish “The late rate rose by …” in two defensible ways and name the comparison behind each.

**Foundations and sequence.** Start with part and whole to establish the denominator of each rate. Subtract the rates to find a rise of 2 percentage points. For relative change, compare that difference to the earlier rate: 2 ÷ 8 = 25%. A small table that places the counts, totals and rates side by side lets the learner see why both descriptions can be true. Reserve sampling uncertainty for a task that asks whether the observed change supports a wider inference. [Office for National Statistics style guide](https://service-manual.ons.gov.uk/content/numbers/percentages)

**Transfer and feedback.** Give the learner a new month with 12 late requests out of 200. Ask for a two-sentence handoff comparing it to the 10-out-of-100 month. A successful handoff says the count rose from 10 to 12 while the rate fell from 10% to 6%, a drop of 4 percentage points. If the learner reports a worse late rate because the count went up, have them write down both denominators and revise the handoff. A later card can retrieve the distinction between a percentage point and a relative change.
