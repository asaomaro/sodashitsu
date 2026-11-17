use serde::Deserialize;
#[derive(Debug,Deserialize,PartialEq)]
struct Front {name:String,description:String}
fn options()->serde_saphyr::Options {serde_saphyr::options!{
 budget:serde_saphyr::budget!{max_documents:1,max_depth:8,flow_nesting_limit:8,max_events:128,max_nodes:64,max_total_scalar_bytes:4096,max_anchors:0,max_aliases:0,max_merge_keys:0,max_inclusion_depth:0},
 reject_unsupported_tags:true,no_schema:true,with_snippet:false,reject_tagged_field_names:true,
 duplicate_keys:serde_saphyr::DuplicateKeyPolicy::Error,
 merge_keys:serde_saphyr::MergeKeyPolicy::Error,
}}
fn main(){
 let good=serde_saphyr::from_str_with_options::<Front>("name: sample\ndescription: >-\n  first\n  second\n",options()).unwrap();assert_eq!(good.description,"first second");
 let cases=[("duplicate","name: a\nname: b\ndescription: d\n"),("alias","name: &a sample\ndescription: *a\n"),("tag","name: !include file\ndescription: d\n"),("sequence","[sample, text]"),("numeric","name: 12\ndescription: d\n"),("boolean","name: true\ndescription: d\n"),("ignored-alias","name: a\ndescription: d\nignored: &a [1]\n"),("null","name: null\ndescription: d\n"),("multidoc","name: a\ndescription: d\n---\nname: b\ndescription: d\n")];
 for (label,text) in cases{let rejected=serde_saphyr::from_str_with_options::<Front>(text,options()).is_err();println!("{}",serde_json::json!({"case":label,"rejected":rejected}));assert!(rejected,"{label}");}
 let deep=format!("name: a\ndescription: d\nignored: {}0{}", "[".repeat(20),"]".repeat(20));assert!(serde_saphyr::from_str_with_options::<Front>(&deep,options()).is_err());println!("folded scalar and ignored-field depth budget: pass");
}
