use sodashitsu_protocol::raw_json::parse_raw;
fn main(){
    for depth in [64,256,1024,4096] {
        let text=format!("{}0{}","[".repeat(depth),"]".repeat(depth));
        let mut value=parse_raw(&text).unwrap();let mut visits=0usize;let mut scanned=0usize;
        for _ in 0..depth {
            scanned+=value.as_str().len();visits+=1;
            let mut child=None;value.visit_array_values(|v|child=Some(v)).unwrap();value=child.unwrap();
        }
        println!("depth={depth} input_bytes={} container_visits={visits} nested_raw_bytes={scanned}",text.len());
    }
}
