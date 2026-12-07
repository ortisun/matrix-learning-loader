/// Minutes a review card takes, for every plan that budgets reviews.
pub const REVIEW_MINUTES: i32 = 2;

#[derive(Debug, PartialEq, Eq)]
pub struct DailyAllocation {
    pub activity_minutes: i32,
    pub review_limit: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpcomingDayInput {
    pub minutes: i32,
    pub due_reviews: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpcomingDayAllocation {
    pub reviews: u64,
    pub activity_minutes: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpcomingAllocation {
    pub days: Vec<UpcomingDayAllocation>,
    pub review_backlog: u64,
}

pub fn daily_allocation(minutes: i32) -> Option<DailyAllocation> {
    if !(10..=180).contains(&minutes) {
        return None;
    }
    let activity_minutes = (minutes / 2).min(20);
    Some(DailyAllocation {
        activity_minutes,
        review_limit: (minutes - activity_minutes) / REVIEW_MINUTES,
    })
}

pub fn upcoming_allocation(days: &[UpcomingDayInput], activities: usize) -> UpcomingAllocation {
    let mut review_backlog = 0_u64;
    let mut remaining_activities = activities;
    let mut allocations = Vec::with_capacity(days.len());

    for day in days {
        review_backlog = review_backlog.saturating_add(day.due_reviews);

        let Some(daily) = daily_allocation(day.minutes) else {
            allocations.push(UpcomingDayAllocation {
                reviews: 0,
                activity_minutes: None,
            });
            continue;
        };

        let (review_capacity, activity_minutes) = if remaining_activities > 0 {
            remaining_activities -= 1;
            (daily.review_limit as u64, Some(daily.activity_minutes))
        } else {
            ((day.minutes / REVIEW_MINUTES) as u64, None)
        };
        let reviews = review_backlog.min(review_capacity);
        review_backlog -= reviews;
        allocations.push(UpcomingDayAllocation {
            reviews,
            activity_minutes,
        });
    }

    UpcomingAllocation {
        days: allocations,
        review_backlog,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserves_study_time_and_caps_review_allocation_for_every_supported_budget() {
        assert_eq!(daily_allocation(9), None);
        assert_eq!(daily_allocation(181), None);
        assert_eq!(
            daily_allocation(10),
            Some(DailyAllocation {
                activity_minutes: 5,
                review_limit: 2,
            })
        );
        for minutes in 10..=180 {
            let allocation = daily_allocation(minutes).unwrap();
            assert!((5..=20).contains(&allocation.activity_minutes));
            let used = allocation.activity_minutes + allocation.review_limit * REVIEW_MINUTES;
            assert!(used <= minutes && minutes - used < REVIEW_MINUTES);
        }
    }

    #[test]
    fn carries_due_review_overflow_forward_without_pulling_future_reviews_earlier() {
        let allocation = upcoming_allocation(
            &[
                UpcomingDayInput {
                    minutes: 10,
                    due_reviews: 5,
                },
                UpcomingDayInput {
                    minutes: 10,
                    due_reviews: 1,
                },
                UpcomingDayInput {
                    minutes: 10,
                    due_reviews: 3,
                },
            ],
            1,
        );

        assert_eq!(
            allocation,
            UpcomingAllocation {
                days: vec![
                    UpcomingDayAllocation {
                        reviews: 2,
                        activity_minutes: Some(5),
                    },
                    UpcomingDayAllocation {
                        reviews: 4,
                        activity_minutes: None,
                    },
                    UpcomingDayAllocation {
                        reviews: 3,
                        activity_minutes: None,
                    },
                ],
                review_backlog: 0,
            }
        );
    }

    #[test]
    fn rest_and_invalid_days_carry_backlog_and_do_not_consume_activities() {
        let allocation = upcoming_allocation(
            &[
                UpcomingDayInput {
                    minutes: 0,
                    due_reviews: 3,
                },
                UpcomingDayInput {
                    minutes: 181,
                    due_reviews: 2,
                },
                UpcomingDayInput {
                    minutes: 10,
                    due_reviews: 0,
                },
            ],
            1,
        );

        assert_eq!(
            allocation.days,
            vec![
                UpcomingDayAllocation {
                    reviews: 0,
                    activity_minutes: None,
                },
                UpcomingDayAllocation {
                    reviews: 0,
                    activity_minutes: None,
                },
                UpcomingDayAllocation {
                    reviews: 2,
                    activity_minutes: Some(5),
                },
            ]
        );
        assert_eq!(allocation.review_backlog, 3);
    }

    #[test]
    fn uses_every_valid_minute_for_reviews_when_no_activity_remains() {
        let allocation = upcoming_allocation(
            &[UpcomingDayInput {
                minutes: 10,
                due_reviews: 7,
            }],
            0,
        );

        assert_eq!(
            allocation,
            UpcomingAllocation {
                days: vec![UpcomingDayAllocation {
                    reviews: 5,
                    activity_minutes: None,
                }],
                review_backlog: 2,
            }
        );
    }

    #[test]
    fn assigns_each_ordered_activity_to_one_valid_day_only() {
        let allocation = upcoming_allocation(
            &[
                UpcomingDayInput {
                    minutes: 10,
                    due_reviews: 0,
                },
                UpcomingDayInput {
                    minutes: 0,
                    due_reviews: 0,
                },
                UpcomingDayInput {
                    minutes: 30,
                    due_reviews: 0,
                },
                UpcomingDayInput {
                    minutes: 30,
                    due_reviews: 0,
                },
            ],
            2,
        );

        assert_eq!(
            allocation
                .days
                .iter()
                .map(|day| day.activity_minutes)
                .collect::<Vec<_>>(),
            vec![Some(5), None, Some(15), None]
        );
    }

    #[test]
    fn handles_supported_boundaries_and_saturates_input_backlog() {
        let allocation = upcoming_allocation(
            &[
                UpcomingDayInput {
                    minutes: 9,
                    due_reviews: u64::MAX,
                },
                UpcomingDayInput {
                    minutes: 10,
                    due_reviews: 1,
                },
                UpcomingDayInput {
                    minutes: 180,
                    due_reviews: 0,
                },
            ],
            2,
        );

        assert_eq!(allocation.days[0].reviews, 0);
        assert_eq!(allocation.days[1].activity_minutes, Some(5));
        assert_eq!(allocation.days[1].reviews, 2);
        assert_eq!(allocation.days[2].activity_minutes, Some(20));
        assert_eq!(allocation.days[2].reviews, 80);
        assert_eq!(allocation.review_backlog, u64::MAX - 82);
    }
}
