//! One interpretation of callback evidence for the analyzer and desktop imports.
//! A complete model window still has no physical calibration.
use serde_json::{json, Value};

pub fn annotate(report: &mut Value) {
    let eligibility = &report["eligibility"];
    let callback = &report["callback"];
    let unpriced = report["device_service"]["total_unknown"].as_u64();
    let unsupported = report["cost_gaps"].as_u64().unwrap_or(0) > 0
        || report["coverage"]["unsupported"]
            .as_object()
            .is_some_and(|ops| !ops.is_empty());
    let peak = callback["conditional_cycles"]["max"].as_u64();
    let budget = report["configuration"]["cycle_budget"].as_f64();
    let ratio = peak
        .zip(budget)
        .filter(|(_, budget)| {
            *budget > 0.
                && !unsupported
                && eligibility["budget"]["available"] == true
                && eligibility["utilization"]["available"] == true
                && eligibility["cost"]["available"] == true
                && callback["argument_conflicts"] == 0
                && report["coverage"]["constant_configuration"] == true
                && callback["samples"]
                    .as_array()
                    .is_some_and(|rows| !rows.is_empty())
        })
        .map(|(peak, budget)| peak as f64 / budget)
        .filter(|x| (*x as f32).is_finite());
    let storage_stop = report["trace"]["reason"] == "storage";
    let complete = !storage_stop
        && unpriced == Some(0)
        && report["level"] == 3
        && eligibility["trace"]["available"] == true
        && eligibility["cost"]["reasons"]
            .as_array()
            .is_some_and(Vec::is_empty);
    let (state, title, reason) = if unsupported {
        (
            "unsupported",
            "Unsupported timing",
            "Some instructions have no cost rule.",
        )
    } else if ratio.is_none() {
        let reason = if callback["samples"].as_array().is_some_and(Vec::is_empty) {
            "No complete audio callback was identified."
        } else if eligibility["budget"]["available"] != true || callback["argument_conflicts"] != 0
        {
            "A consistent block budget could not be derived."
        } else {
            "The recorded events cannot establish a callback cost."
        };
        ("unavailable", "Demand unavailable", reason)
    } else if !complete {
        let reason = if unpriced.is_some_and(|n| n > 0) {
            "Peripheral waits can add unknown delay."
        } else if unpriced.is_none() {
            "Device service costs were not measured."
        } else {
            "Coverage or execution order limits this estimate."
        };
        ("incomplete", "Incomplete timing evidence", reason)
    } else {
        (
            "complete",
            "Complete model window",
            "The model lacks hardware calibration.",
        )
    };
    // Discard legacy margin fields and recompute the display state on import.
    // This never grants hardware eligibility to reports from the current schema.
    report["timing_evidence"] = json!({
        "state":state, "storage_limited":storage_stop, "title":title, "reason":reason, "modeled_peak_fraction":ratio,
        "unpriced_device_events":unpriced, "hardware_headroom":null,
        "calibration":"pending", "warning": if storage_stop {
            "Partial trace. Storage limit reached. Experimental model. Hardware headroom unavailable."
        } else {
            "Experimental model. Hardware headroom unavailable."
        }
    });
    report["callback"]["min_margin_cycles"] = Value::Null;
    report["callback"]["classification"] = json!(if state == "complete" {
        "Experimental estimate only"
    } else {
        "Insufficient timing evidence"
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Value {
        json!({
            "level":3, "coverage":{"constant_configuration":true},
            "configuration":{"cycle_budget":1000}, "device_service":{"total_unknown":0},
            "eligibility":{
                "budget":{"available":true}, "cost":{"available":true,"reasons":[]},
                "trace":{"available":true}, "utilization":{"available":true},
                "hardware":{"available":false}
            },
            "callback":{"conditional_cycles":{"max":4},"argument_conflicts":0,
                "samples":[{"modeled":4}],"min_margin_cycles":996,"classification":"Within modeled budget"}
        })
    }
    fn check(mut r: Value, state: &str, eligible: bool) {
        annotate(&mut r);
        assert_eq!(r["timing_evidence"]["state"], state);
        assert_eq!(
            r["timing_evidence"]["modeled_peak_fraction"],
            json!(eligible.then_some(0.004))
        );
        assert_eq!(r["eligibility"]["hardware"]["available"], false);
        assert_eq!(r["timing_evidence"]["hardware_headroom"], Value::Null);
        assert_eq!(r["callback"]["min_margin_cycles"], Value::Null);
        assert_ne!(r["callback"]["classification"], "Within modeled budget");
    }
    #[test]
    fn complete_model_still_uncalibrated() {
        check(fixture(), "complete", true);
    }
    #[test]
    fn incomplete_exposes_unknown_service() {
        let mut r = fixture();
        r["device_service"]["total_unknown"] = json!(2063);
        annotate(&mut r);
        assert_eq!(r["timing_evidence"]["unpriced_device_events"], 2063);
        check(r, "incomplete", true);
        let mut prefix = fixture();
        prefix["eligibility"]["trace"]["available"] = json!(false);
        check(prefix, "incomplete", true);
        let mut missing = fixture();
        missing["device_service"] = Value::Null;
        check(missing, "incomplete", true);
    }
    #[test]
    fn unsupported_suppresses_ratio_even_in_legacy_report() {
        let mut r = fixture();
        r["coverage"]["unsupported"] = json!({"udf":1});
        check(r, "unsupported", false);
    }
    #[test]
    fn unavailable_withholds_missing_or_conflicting_estimates() {
        for (field, value) in [
            ("/callback/samples", json!([])),
            ("/configuration/cycle_budget", json!(0)),
            ("/callback/argument_conflicts", json!(1)),
            ("/eligibility/cost/available", json!(false)),
            ("/eligibility/budget/available", json!(false)),
            ("/eligibility/utilization/available", json!(false)),
        ] {
            let mut r = fixture();
            *r.pointer_mut(field).unwrap() = value;
            check(r, "unavailable", false);
        }
    }
}
