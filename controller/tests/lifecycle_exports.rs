use std::future::Future;

fn check_result(_: impl Future<Output = sot_controller::Result<()>>) {}

#[test]
fn lifecycle_operations_use_the_controller_result_at_each_export_path() {
  check_result(sot_controller::app::run());
  check_result(sot_controller::prelude::controller_app_run());
  check_result(sot_controller::controller_app_run());
  check_result(sot_controller::controller_app_restart());
  check_result(sot_controller::controller_app_stop());
}

#[test]
fn diagnostic_boundary_preserves_the_controller_error_type() {
  let result: sot_controller::Report<()> = Err(sot_controller::Error::SignalFailed { pid: 42 }.into());
  let result: sot_controller::prelude::ControllerErrorReport<()> = result;
  assert!(matches!(
    result,
    Err(report) if matches!(report.downcast_ref::<sot_controller::Error>(), Some(sot_controller::Error::SignalFailed { pid: 42 }))
  ));
}
