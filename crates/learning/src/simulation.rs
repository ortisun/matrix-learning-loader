//! Deterministic engines for lesson simulations (ADR 0014). They return
//! structured steps; the web crate turns them into localized text.

/// Parameters of a Deployment rolling update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RollingUpdate {
    pub replicas: u32,
    pub max_surge: u32,
    pub max_unavailable: u32,
    /// New Pods never pass their readiness probe.
    pub readiness_fails: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RollingError {
    /// Replicas must be 1 to 10.
    Replicas,
    /// `maxSurge` and `maxUnavailable` cannot both be zero, and neither may exceed the replicas.
    Limits,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepKind {
    /// The Deployment's template changed; the new ReplicaSet exists with no Pods.
    Start,
    /// The controller removed old Pods and/or created new ones.
    Scale { removed: u32, created: u32 },
    /// New Pods passed readiness and joined the Service.
    Ready { became: u32 },
    /// New Pods run but fail readiness, so they do not count as available.
    NotReady,
    /// Every replica runs the new version; the old ReplicaSet keeps 0 replicas for rollback.
    Complete,
    /// Nothing can change without breaking the limits; the rollout stalls.
    Stalled,
}

/// The cluster after one step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RollingStep {
    pub kind: StepKind,
    pub old_running: u32,
    pub terminating: u32,
    pub new_creating: u32,
    pub new_ready: u32,
    pub new_not_ready: u32,
}

impl RollingStep {
    /// Pods that exist, including those still terminating.
    pub fn total(&self) -> u32 {
        self.old_running + self.new_creating + self.new_ready + self.new_not_ready
    }

    /// Pods that receive traffic from the Service.
    pub fn available(&self) -> u32 {
        self.old_running + self.new_ready
    }
}

impl RollingUpdate {
    pub fn validate(&self) -> Result<(), RollingError> {
        if !(1..=10).contains(&self.replicas) {
            return Err(RollingError::Replicas);
        }
        if (self.max_surge == 0 && self.max_unavailable == 0)
            || self.max_surge > self.replicas
            || self.max_unavailable > self.replicas
        {
            return Err(RollingError::Limits);
        }
        Ok(())
    }

    /// Every step of the rollout, from the template change to completion or a stall.
    ///
    /// Each round the controller first scales the old ReplicaSet down as far as
    /// `replicas - maxUnavailable` available Pods allow, then scales the new one
    /// up as far as `replicas + maxSurge` total Pods allow. New Pods then become
    /// ready in one step (or never, when readiness fails).
    pub fn steps(&self) -> Result<Vec<RollingStep>, RollingError> {
        self.validate()?;
        let replicas = self.replicas;
        let mut state = RollingStep {
            kind: StepKind::Start,
            old_running: replicas,
            terminating: 0,
            new_creating: 0,
            new_ready: 0,
            new_not_ready: 0,
        };
        let mut steps = vec![state];
        for _ in 0..(4 * replicas + 4) {
            let minimum = replicas - self.max_unavailable;
            let removed = state
                .available()
                .saturating_sub(minimum)
                .min(state.old_running);
            state.old_running -= removed;
            state.terminating = removed;
            let new_pods = state.new_creating + state.new_ready + state.new_not_ready;
            let room = (replicas + self.max_surge).saturating_sub(state.old_running + new_pods);
            let created = (replicas - new_pods).min(room);
            state.new_creating += created;
            if removed == 0 && created == 0 {
                state.terminating = 0;
                let done = state.old_running == 0 && state.new_ready == replicas;
                state.kind = if done {
                    StepKind::Complete
                } else {
                    StepKind::Stalled
                };
                if !done {
                    steps.push(state);
                }
                return Ok(steps);
            }
            state.kind = StepKind::Scale { removed, created };
            steps.push(state);
            state.terminating = 0;
            let became = state.new_creating;
            state.new_creating = 0;
            if self.readiness_fails {
                state.new_not_ready += became;
                state.kind = StepKind::NotReady;
            } else {
                state.new_ready += became;
                state.kind = StepKind::Ready { became };
            }
            if state.old_running == 0 && state.new_ready == replicas {
                state.kind = StepKind::Complete;
                steps.push(state);
                return Ok(steps);
            }
            steps.push(state);
        }
        state.kind = StepKind::Stalled;
        steps.push(state);
        Ok(steps)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn update(
        replicas: u32,
        max_surge: u32,
        max_unavailable: u32,
        readiness_fails: bool,
    ) -> RollingUpdate {
        RollingUpdate {
            replicas,
            max_surge,
            max_unavailable,
            readiness_fails,
        }
    }

    #[test]
    fn limits_are_never_broken_and_the_rollout_completes() {
        for (surge, unavailable) in [(1, 0), (0, 1), (1, 1), (2, 1), (4, 4)] {
            let plan = update(4, surge, unavailable, false);
            let steps = plan.steps().unwrap();
            assert_eq!(steps.first().unwrap().kind, StepKind::Start);
            let last = steps.last().unwrap();
            assert_eq!(
                last.kind,
                StepKind::Complete,
                "{surge}/{unavailable}: {steps:?}"
            );
            assert_eq!((last.old_running, last.new_ready), (0, 4));
            for step in &steps {
                assert!(step.total() <= 4 + surge, "surge exceeded: {step:?}");
                assert!(
                    step.available() >= 4 - unavailable,
                    "too few available: {step:?}"
                );
            }
        }
    }

    #[test]
    fn default_strategy_steps() {
        // maxSurge 1, maxUnavailable 1 with 4 replicas: remove 1 and create 2,
        // then the two new Pods become ready.
        let steps = update(4, 1, 1, false).steps().unwrap();
        assert_eq!(
            steps[1].kind,
            StepKind::Scale {
                removed: 1,
                created: 2
            }
        );
        assert_eq!(
            (
                steps[1].old_running,
                steps[1].new_creating,
                steps[1].terminating
            ),
            (3, 2, 1)
        );
        assert_eq!(steps[2].kind, StepKind::Ready { became: 2 });
        assert_eq!(steps[2].available(), 5);
    }

    #[test]
    fn failing_readiness_stalls_without_losing_availability() {
        let steps = update(4, 1, 0, true).steps().unwrap();
        let last = steps.last().unwrap();
        assert_eq!(last.kind, StepKind::Stalled);
        assert_eq!(
            last.old_running, 4,
            "no old Pod leaves while new ones are not ready"
        );
        assert!(steps.iter().all(|step| step.available() >= 4));
        let with_unavailable = update(4, 1, 1, true).steps().unwrap();
        assert_eq!(
            with_unavailable.last().unwrap().available(),
            3,
            "maxUnavailable Pods may be lost"
        );
    }

    #[test]
    fn invalid_limits_are_rejected() {
        assert_eq!(update(4, 0, 0, false).steps(), Err(RollingError::Limits));
        assert_eq!(update(0, 1, 1, false).steps(), Err(RollingError::Replicas));
        assert_eq!(update(3, 4, 0, false).steps(), Err(RollingError::Limits));
    }
}
