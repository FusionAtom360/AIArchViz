// SPDX-License-Identifier: MIT
// Path C (spec 12.1): the mesh components hold the GLB's own triangles.
// Nothing is derived from profiles or parameters. Collision is not made from
// these meshes (12.1).

#include "ArchVizSceneLoader.h"

#include "ArchVizScenePackage.h"
#include "GameFramework/Actor.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "ProceduralMeshComponent.h"

namespace ArchViz
{
	namespace
	{
		/** Places `Component` under the owner's root at a world position. */
		void Attach(AActor& Owner, USceneComponent& Component, const FVector& At)
		{
			Component.SetMobility(EComponentMobility::Movable);
			Component.SetupAttachment(Owner.GetRootComponent());
			Component.SetRelativeLocation(At);
			Component.RegisterComponent();
			Owner.AddInstanceComponent(&Component);
		}

		/** One section with a vertex per triangle corner, so faces shade flat. */
		void FillSection(UProceduralMeshComponent& Component, const FMesh& Mesh)
		{
			TArray<FVector> Positions, Normals;
			TArray<int32> Triangles;
			for (int32 I = 0; I + 2 < Mesh.Indices.Num(); I += 3)
			{
				const FVector A = Mesh.Positions[Mesh.Indices[I]];
				const FVector B = Mesh.Positions[Mesh.Indices[I + 1]];
				const FVector C = Mesh.Positions[Mesh.Indices[I + 2]];
				// UE's front faces have the right-hand normal pointing inward.
				const FVector Normal = -FVector::CrossProduct(B - A, C - A).GetSafeNormal();
				for (const FVector& Corner : { A, B, C })
				{
					Triangles.Add(Positions.Add(Corner));
					Normals.Add(Normal);
				}
			}
			Component.CreateMeshSection_LinearColor(0, Positions, Triangles, Normals,
				TArray<FVector2D>(), TArray<FLinearColor>(), TArray<FProcMeshTangent>(), false);
		}

		class FBufferLoader final : public ISceneLoader
		{
		public:
			virtual bool Load(const FString& PackageDir, AActor& Owner, FLoadResult& Out, FString& Error) override
			{
				const FString SceneFile = PackageDir / TEXT("scene.json");
				FString Json;
				if (!FFileHelper::LoadFileToString(Json, *SceneFile))
				{
					Error = FString::Printf(TEXT("cannot read %s"), *SceneFile);
					return false;
				}
				FScene Scene;
				if (!ParseScene(Json, Scene, Error))
				{
					return false;
				}
				// Read every mesh first, so a bad package makes no components.
				TArray<FMesh> Meshes;
				Meshes.SetNum(Scene.Elements.Num());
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
					if (!ReadGlb(Bytes, Meshes[I], Error))
					{
						Error = FString::Printf(TEXT("%s: %s"), *Name, *Error);
						return false;
					}
				}

				if (!Owner.GetRootComponent())
				{
					USceneComponent* Root = NewObject<USceneComponent>(&Owner);
					Owner.SetRootComponent(Root);
					Root->RegisterComponent();
				}
				for (const FFiducial& Fiducial : Scene.Fiducials)
				{
					USceneComponent* Component = NewObject<USceneComponent>(&Owner);
					Attach(Owner, *Component, Fiducial.Position);
					Out.Fiducials.Add(Fiducial.Name, Component);
				}
				for (int32 I = 0; I < Scene.Elements.Num(); ++I)
				{
					if (Scene.Elements[I].Mesh.IsEmpty())
					{
						continue;
					}
					UProceduralMeshComponent* Component = NewObject<UProceduralMeshComponent>(&Owner);
					Attach(Owner, *Component, Scene.Elements[I].Translation);
					FillSection(*Component, Meshes[I]);
					Out.Elements.Add(Scene.Elements[I].Id, Component);
				}
				return true;
			}
		};
	}

	TUniquePtr<ISceneLoader> MakeBufferLoader()
	{
		return MakeUnique<FBufferLoader>();
	}
}
