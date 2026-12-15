use std::future::Future;

fn check_result(_: impl Future<Output = sot_engine::Result<()>>) {}

#[test]
fn lifecycle_operations_use_the_engine_result_at_each_export_path() {
  check_result(sot_engine::app::run());
  check_result(sot_engine::prelude::engine_app_run());
  check_result(sot_engine::engine_app_run());
  check_result(sot_engine::engine_app_restart());
  check_result(sot_engine::engine_app_stop());
}

#[test]
fn diagnostic_boundary_preserves_the_engine_error_type() {
  let result: sot_engine::Report<()> = Err(sot_engine::Error::SignalFailed { pid: 42 }.into());
  let result: sot_engine::prelude::EngineErrorReport<()> = result;
  assert!(matches!(
    result,
    Err(report) if matches!(report.downcast_ref::<sot_engine::Error>(), Some(sot_engine::Error::SignalFailed { pid: 42 }))
  ));
}
