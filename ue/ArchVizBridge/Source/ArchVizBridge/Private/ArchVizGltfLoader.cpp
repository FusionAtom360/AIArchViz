// SPDX-License-Identifier: MIT
// Path B (spec 12.1, Q-121 2): glTFRuntime turns each element GLB into a
// static mesh. Collision is not made from these meshes (12.1).

#include "ArchVizLoadCommon.h"

#include "Components/StaticMeshComponent.h"
#include "Engine/StaticMesh.h"
#include "GameFramework/Actor.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "glTFRuntimeAsset.h"
#include "glTFRuntimeFunctionLibrary.h"

namespace ArchViz
{
	namespace
	{
		/**
		 * Gives every triangle its own corners with its face normal, as path C.
		 * The package has no normals, and glTFRuntime writes each triangle's
		 * normal onto the corners it shares, so the last one wins.
		 */
		void Flatten(FglTFRuntimePrimitive& Primitive)
		{
			TArray<FVector> Positions, Normals;
			TArray<uint32> Indices;
			for (int32 I = 0; I + 2 < Primitive.Indices.Num(); I += 3)
			{
				const FVector A = Primitive.Positions[Primitive.Indices[I]];
				const FVector B = Primitive.Positions[Primitive.Indices[I + 1]];
				const FVector C = Primitive.Positions[Primitive.Indices[I + 2]];
				const FVector Normal = -FVector::CrossProduct(B - A, C - A).GetSafeNormal();
				for (const FVector& Corner : { A, B, C })
				{
					Indices.Add(Positions.Add(Corner));
					Normals.Add(Normal);
				}
			}
			Primitive.Positions = MoveTemp(Positions);
			Primitive.Normals = MoveTemp(Normals);
			Primitive.Indices = MoveTemp(Indices);
		}

		class FGltfLoader final : public ISceneLoader
		{
		public:
			virtual bool Load(const FString& PackageDir, AActor& Owner, FLoadResult& Out, FString& Error) override
			{
				FScene Scene;
				if (!ReadScene(PackageDir, Scene, Error))
				{
					return false;
				}

				// glTF is (x, z, -y) in meters, so UE = (x, z, y) * 100, as path C.
				FglTFRuntimeConfig Config;
				Config.TransformBaseType = EglTFRuntimeTransformBaseType::Matrix;
				Config.BasisMatrix = FMatrix(FPlane(1, 0, 0, 0), FPlane(0, 0, 1, 0), FPlane(0, 1, 0, 0),
					FPlane(0, 0, 0, 1));
				Config.SceneScale = 100;

				FglTFRuntimeStaticMeshConfig MeshConfig;
				MeshConfig.bAllowCPUAccess = true;
				MeshConfig.bBuildSimpleCollision = false;
				MeshConfig.bBuildComplexCollision = false;

				// Make every mesh first, so a bad package makes no components.
				TArray<UStaticMesh*> Meshes;
				Meshes.SetNumZeroed(Scene.Elements.Num());
				for (int32 I = 0; I < Scene.Elements.Num(); ++I)
				{
					const FString& Name = Scene.Elements[I].Mesh;
					if (Name.IsEmpty())
					{
						continue;
					}
					TArray<uint8> Bytes;
					if (!FFileHelper::LoadFileToArray(Bytes, *(PackageDir / Name)))
					{
						Error = FString::Printf(TEXT("cannot read %s"), *Name);
						return false;
					}
					UglTFRuntimeAsset* Asset = UglTFRuntimeFunctionLibrary::glTFLoadAssetFromData(Bytes, Config);
					FglTFRuntimeMeshLOD Lod;
					if (Asset && Asset->LoadMeshAsRuntimeLOD(0, Lod, FglTFRuntimeMaterialsConfig()))
					{
						for (FglTFRuntimePrimitive& Primitive : Lod.Primitives)
						{
							Flatten(Primitive);
						}
						Meshes[I] = Asset->LoadStaticMeshFromRuntimeLODs({ Lod }, MeshConfig);
					}
					if (!Meshes[I])
					{
						Error = FString::Printf(TEXT("%s: glTFRuntime made no static mesh"), *Name);
						return false;
					}
				}

				PlaceFiducials(Owner, Scene, Out);
				for (int32 I = 0; I < Scene.Elements.Num(); ++I)
				{
					if (!Meshes[I])
					{
						continue;
					}
					UStaticMeshComponent* Component = NewObject<UStaticMeshComponent>(&Owner);
					Component->SetStaticMesh(Meshes[I]);
					Component->SetCollisionEnabled(ECollisionEnabled::NoCollision);
					Attach(Owner, *Component, Scene.Elements[I].Translation);
					Out.Elements.Add(Scene.Elements[I].Id, Component);
				}
				return true;
			}
		};
	}

	TUniquePtr<ISceneLoader> MakeGltfLoader()
	{
		return MakeUnique<FGltfLoader>();
	}
}
