use std::io::{self,BufRead};
fn main(){
    let mut buffer=ryu_js::Buffer::new();
    for line in io::stdin().lock().lines(){
        let line=line.expect("probe input");let number=line.parse::<f64>().expect("owned numeric corpus");
        if number.is_finite(){println!("{}",buffer.format_finite(number));}else{println!("null");}
    }
}
