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
